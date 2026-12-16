//! A contract that names a pattern: read as the whole contract it
//! stands for, with the hashes and the freshness of a file like any
//! other.

use super::super::table::{self, Decision};
use super::*;

const PLACE_ORDER: &str = include_str!("../../pattern/fixtures/place-order.json");

/// Each cell of the contract `text` by what decides it: the rule, or
/// `-`, and whether the rule says it cannot happen.
fn cells(text: &str) -> BTreeMap<String, (String, bool)> {
    let table = table::read(text).unwrap();
    let mut all = BTreeMap::new();
    for at in table.situations() {
        for event in table.events() {
            let rule = table.cell(at, event).map(|rule| &table.rules[rule.0]);
            let name = format!("{}/{}", table.text(at), table.events[event.0].id);
            all.insert(
                name,
                rule.map_or(("-".to_owned(), false), |rule| {
                    let impossible = matches!(rule.decision, Decision::Impossible { .. });
                    (rule.id.clone(), impossible)
                }),
            );
        }
    }
    all
}

fn undecided(text: &str) -> Vec<String> {
    let cells = cells(text).into_iter();
    cells
        .filter(|(_, (rule, _))| rule == "-")
        .map(|(cell, _)| cell)
        .collect()
}

#[test]
fn a_pattern_decides_every_cell_but_the_one_of_a_fault_it_does_not_list() {
    assert_eq!(undecided(PLACE_ORDER), ["once/unknown/late-resend"]);
    let listed = edited(PLACE_ORDER, |contract| {
        contract["faults"] = json!(["answer_lost_closed", "resend_late"]);
    });
    assert_eq!(undecided(&listed), Vec::<String>::new());

    let expected: Vec<(String, String)> = cells(PLACE_ORDER)
        .into_iter()
        .filter(|(_, (rule, impossible))| rule != "-" && !impossible)
        .map(|(cell, (rule, _))| (cell, rule))
        .collect();
    let expected: Vec<(&str, &str)> = expected
        .iter()
        .map(|(cell, rule)| (cell.as_str(), rule.as_str()))
        .collect();
    assert_eq!(
        expected,
        [
            ("absent/none/lost-answer", "lost-after-run"),
            ("absent/none/lost-request", "lost-before-run"),
            ("absent/none/send", "send-new"),
            ("absent/unknown/late-resend", "resend-before-run"),
            ("absent/unknown/lost-answer", "resend-answer-lost"),
            ("absent/unknown/lost-request", "resend-lost"),
            ("absent/unknown/resend", "resend-before-run"),
            ("once/unknown/lost-answer", "resend-answer-lost"),
            ("once/unknown/lost-request", "resend-lost"),
            ("once/unknown/resend", "resend-after-run"),
        ]
    );
}

#[test]
fn a_pattern_s_contract_is_drawn_in_its_own_words() {
    let project = Project::with(&[("contracts/place-order.json", PLACE_ORDER)]);
    let contract = project.drawn("place-order");
    assert_eq!(contract.title.as_str(), "Place an order, and send it again");
    let says = |id: &str| {
        let invariant = contract.invariants.iter().find(|one| one.id == id);
        invariant.map(|one| one.says.as_str())
    };
    assert_eq!(contract.invariants.len(), 4);
    assert_eq!(
        says("effects-once"),
        Some("One request makes 1 order and 1 receipt email, however many times Shop sends it.")
    );
    assert_eq!(
        says("survives-answer-lost-silent"),
        Some(
            "The answer is lost on a connection that still looks open to orders-api. One request \
             still makes 1 order and 1 receipt email."
        )
    );
    let about = contract.about.unwrap();
    assert!(
        about.contains("Taken for granted, and not checked: Shop sends one request at a time")
            && about.contains("The network never delivers one request twice."),
        "{about}"
    );
    assert_eq!(contract.summary.cells.undecided_reached, 1);
}

#[test]
fn every_problem_of_a_pattern_s_contract_is_told_at_once() {
    let wrong = edited(PLACE_ORDER, |contract| {
        contract["client"]["gives_up"] = json!("30s");
        contract["server"]["replays"] = json!("sometimes");
        contract["server"]["id"] = json!("client");
        contract["effects"][0]["times"] = json!(2);
        contract["effects"][1]["times"] = json!(0);
        contract["faults"] = json!(["request_lost", "request_lost", "server_down"]);
    });
    let project = Project::with(&[("contracts/place-order.json", &wrong)]);
    assert_eq!(
        project.problems("place-order"),
        [
            "server.id is `client`, which is the client's too",
            "client.gives_up is 30s and server.keeps is 30s: the answer is forgotten before the \
             client sends again",
            "server.replays is `sometimes`: one of `any`, `undelivered`, `never`",
            "effects[0] (order): times is 2: the first effect is the one the state is told from, \
             and one request makes one",
            "effects[1] (receipt): times is 0: leave out an effect a request does not make",
            "faults[1]: `request_lost` is in faults twice",
            "faults[2] is `server_down`: one of `request_lost`, `answer_lost_closed`, \
             `answer_lost_silent`, `request_late`, `request_twice`, `resend_late`",
        ]
    );

    for (edit, problem) in [
        (
            json!({ "pattern": "two-phase-commit" }),
            "pattern is \"two-phase-commit\": Cox has `idempotent-retry`",
        ),
        (json!({ "rules": [] }), "unknown field `rules`"),
        (
            json!({ "mutations": [{ "id": "m", "breaks": "b", "protects": ["send-old"], "fail": ["t"] }] }),
            "mutations[0] (m): protects names `send-old`, which is no rule",
        ),
    ] {
        let text = edited(PLACE_ORDER, |contract| {
            for (key, value) in edit.as_object().unwrap() {
                contract[key] = value.clone();
            }
        });
        project.write("contracts/place-order.json", &text);
        let problems = project.problems("place-order");
        assert!(
            problems.len() == 1 && problems[0].starts_with(problem),
            "{problems:?}"
        );
    }
}

/// The record of a pattern's item is fresh while the item is as it was,
/// whatever else of the declaration changes.
#[test]
fn a_record_of_a_pattern_is_stale_once_what_it_expects_changed() {
    let project = Project::with(&[
        ("contracts/place-order.json", PLACE_ORDER),
        ("src/orders/service.ts", "export const place = 1;\n"),
    ]);
    project.init("");
    let commit = project.commit("");
    project.write(
        "contracts/place-order.evidence.json",
        &json!({ "records": [
            { "for": "effects-once", "verdict": "conformant", "commit": commit, "test": "a" },
            { "for": "resend-after-run", "verdict": "conformant", "commit": commit, "test": "a" },
        ] })
        .to_string(),
    );
    let fresh = |text: &str| {
        project.write("contracts/place-order.json", text);
        let contract = project.drawn("place-order");
        (
            contract.invariants[0].proof.records[0].fresh.clone(),
            rule(&contract, "resend-after-run").proof.records[0]
                .fresh
                .clone(),
        )
    };
    let rewritten = || Fresh::Stale {
        why: vec![Why::Rewritten],
    };
    assert_eq!(fresh(PLACE_ORDER), (Fresh::Fresh, Fresh::Fresh));
    let model_alone = edited(PLACE_ORDER, |contract| {
        contract["server"]["replays"] = json!("any");
    });
    assert_eq!(fresh(&model_alone), (Fresh::Fresh, Fresh::Fresh));
    let twice = edited(PLACE_ORDER, |contract| {
        contract["effects"][1]["times"] = json!(2);
    });
    assert_eq!(fresh(&twice), (rewritten(), Fresh::Fresh));
    let late = edited(PLACE_ORDER, |contract| {
        contract["faults"] = json!(["answer_lost_closed", "resend_late"]);
    });
    assert_eq!(fresh(&late), (Fresh::Fresh, rewritten()));
}
