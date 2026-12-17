//! What the page is told of a contract's Quint model: one of its own and
//! its pattern's, beside the code, and what of it needs attention.

use super::*;
use crate::contract::{ValRan, vals_of, vals_written};
use crate::pattern::Tried;

const PLACE_ORDER: &str = include_str!("../../pattern/fixtures/place-order.json");

const SPEC: &str = "\
// Orders that are sent again.
module orders {
  const WITHIN: int
  type View = Waiting | Told
  type Order = { id: int, intent: int }
  var orders: Set[Order]
  var view: View
  // Whether an answer is given again
  pure def isGivenAgain(at: int, now: int): bool = at >= now - WITHIN
  action init = all { orders' = Set(), view' = Waiting }
  action receive = all {
    not(isGivenAgain(0, 9)),
    orders' = orders.union(Set({ id: 1, intent: 1 })),
    view' = view,
  }
  action step = receive
  // What is to hold
  val oneOrder = Set(1).forall(i => orders.filter(o => o.intent == i).size() <= 1)
  val toldOnce = view == Told implies orders.size() >= 1
}
module now { import orders(WITHIN = 30).* }
";

const CODE: &str = "\
export interface Order {
  id: string;
}
export const policy = {
  within: 30_000,
};
export function judge(at: number, now: number) {
  return at >= now - policy.within;
}
export function again(at: number, now: number) {
  return at >= now - policy.within;
}
";

fn said() -> Value {
    json!({
        "title": "Orders",
        "paths": ["src/"],
        "invariants": [
            { "id": "one-order", "says": "One wish makes one order" },
            { "id": "told-once", "says": "Who is told has an order" },
        ],
        "model": {
            "file": "orders.qnt",
            "main": "now",
            "properties": { "one-order": "oneOrder", "told-once": "toldOnce" },
            "pairs": [
                { "id": "orders", "symbols": ["orders"], "code": { "name": "Order" },
                  "see": [{ "state": "orders" }],
                  "links": [
                      { "says": "Its id", "quint": [{ "in": "Order", "has": "id: int" }],
                        "code": [{ "code": "src/order.ts", "has": "id: string" }] },
                      { "says": "Its intent", "quint": ["intent: int"], "note": "Nothing has it",
                        "tag": "helper", "gap": true, "symbols": ["Order.intent"] },
                  ] },
                { "id": "judge", "symbols": ["isGivenAgain", "WITHIN"],
                  "links": [{ "says": "Within the time", "quint": ["at >= now - WITHIN"],
                              "code": [{ "code": "src/order.ts:8", "has": "at >= now - policy.within" }] }] },
            ],
            "assumptions": [
                { "id": "clock", "symbols": ["WITHIN"], "state": "substituted", "test": "a fake clock" },
                { "id": "library", "symbols": ["view", "Told"],
                  "links": [{ "says": "The screen", "quint": ["var view: View"],
                              "code": [{ "code": "lib/view.ts", "has": "told()" }] }] },
            ],
            "observed": [{ "id": "orders", "quint": "orders.size()", "by": "GET /orders", "says": "Orders" }],
        },
    })
}

fn built(contract: &Value) -> Project {
    let project = Project::with(&[
        ("contracts/orders/contract.json", &contract.to_string()),
        ("contracts/orders/orders.qnt", SPEC),
        ("src/order.ts", CODE),
        ("lib/view.ts", "export const told = () => told();\n"),
        ("maps/shop.json", MAP),
    ]);
    project.init("");
    project.commit("");
    project
}

fn model_of(project: &Project, name: &str) -> Value {
    let model = project.drawn(name).model;
    serde_json::to_value(model.expect("the contract has a model")).unwrap()
}

/// The text that a token of the page's is of.
fn text_at<'m>(model: &'m Value, side: &str, token: &Value) -> &'m str {
    let file = &model[if side == "quint" { "files" } else { "sources" }]
        [usize::try_from(token["file"].as_u64().unwrap()).unwrap()];
    let line = token["line"].as_u64().unwrap();
    let text = if side == "quint" {
        &file["lines"][usize::try_from(line).unwrap() - 1]
    } else {
        let lines = file["lines"].as_array().unwrap();
        &lines.iter().find(|one| one["n"] == line).unwrap()["text"]
    };
    let at = |end: &str| usize::try_from(token[end].as_u64().unwrap()).unwrap();
    &text.as_str().unwrap()[at("from")..at("to")]
}

fn symbols(pieces: &Value) -> Vec<&str> {
    let pieces = pieces.as_array().unwrap().iter();
    pieces.filter_map(|one| one["symbol"].as_str()).collect()
}

fn keep(project: &Project, text: &str) {
    let ran = |val: &str, breaks| ValRan {
        val: val.to_owned(),
        of: ValRan::sum(text, "now"),
        breaks,
        tried: Tried { runs: 10, steps: 5 },
        steps: Vec::new(),
    };
    let all = [ran("oneOrder", true), ran("toldOnce", false)];
    let file = vals_of(&project.0.join("contracts/orders"));
    std::fs::create_dir_all(file.parent().unwrap()).unwrap();
    std::fs::write(file, vals_written(&all)).unwrap();
}

fn of_model(contract: &Contract) -> Vec<(Needs, &str)> {
    let all = contract.attention.iter();
    all.map(|one| (one.kind, one.says.as_str()))
        .filter(|(_, says)| says.contains("orders.qnt"))
        .collect()
}

#[test]
fn each_property_is_told_by_the_val_that_says_it() {
    let model = model_of(&built(&said()), "orders");
    assert_eq!(model["problems"], json!([]));
    assert_eq!(
        (&model["kind"], &model["name"]),
        (&json!("domain"), &json!("orders.qnt"))
    );
    let one = &model["properties"][0];
    assert_eq!(
        (&one["says"], &one["val"]),
        (&json!("One wish makes one order"), &json!("oneOrder"))
    );
    assert_eq!(symbols(&one["expr"]), ["orders", "Order.intent"]);
    assert_eq!(text_at(&model, "quint", &one["at"]), "oneOrder");
    assert_eq!(
        symbols(&model["properties"][1]["expr"]),
        ["view", "Told", "orders"]
    );
}

#[test]
fn a_pair_is_told_with_both_texts_where_they_are_and_what_it_affects() {
    let model = model_of(&built(&said()), "orders");
    let [orders, judge] = [0, 1].map(|nth| &model["pairs"][nth]);
    let its_id = &orders["links"][0];
    assert_eq!(text_at(&model, "quint", &its_id["quint"][0]), "id: int");
    assert_eq!(text_at(&model, "code", &its_id["code"][0]), "id: string");
    let gap = &orders["links"][1];
    assert_eq!((&gap["gap"], &gap["code"]), (&json!(true), &json!([])));
    // The text is there twice, and the line says which.
    assert_eq!(judge["links"][0]["code"][0]["line"], 8);
    assert_eq!(
        (&orders["group"], &judge["group"]),
        (&json!("state"), &json!("rule"))
    );
    assert_eq!(
        orders["affects"][0],
        json!({ "property": "one-order", "direct": true, "through": [] })
    );
    assert_eq!(
        judge["affects"][0],
        json!({ "property": "one-order", "direct": false, "through": ["orders"] })
    );
    assert_eq!(model["observed"][0]["symbols"], json!(["orders"]));
    let states = ["pairs", "assumptions"].map(|list| {
        let list = model[list].as_array().unwrap().iter();
        list.map(|one| one["state"].as_str().unwrap().to_owned())
            .collect::<Vec<_>>()
    });
    assert_eq!(
        states,
        [["watched", "watched"], ["substituted", "not_watched"]]
    );
}

#[test]
fn a_text_is_followed_as_its_file_changes_and_told_once_it_is_gone() {
    let project = built(&said());
    let before = project.tag("orders");
    project.write("src/order.ts", &format!("// Moved.\n{CODE}"));
    assert_ne!(project.tag("orders"), before);
    let model = model_of(&project, "orders");
    assert_eq!(model["pairs"][0]["links"][0]["code"][0]["line"], 3);

    project.write("src/order.ts", &CODE.replace("id: string", "id: number"));
    let contract = project.drawn("orders");
    let told = of_model(&contract);
    assert!(
        told.contains(&(
            Needs::Stale,
            "The code paired with orders.qnt is not as the contract says, for orders."
        )),
        "{told:?}"
    );
    project.write(
        "contracts/orders/orders.qnt",
        &SPEC.replace("oneOrder", "singleOrder"),
    );
    let model = model_of(&project, "orders");
    assert_eq!(
        model["problems"],
        json!(["orders.qnt に、one-order の `oneOrder` がない"])
    );
}

#[test]
fn what_quint_found_counts_until_the_specification_changes() {
    let project = built(&said());
    let found = |project: &Project| {
        let model = model_of(project, "orders");
        [0, 1].map(|nth| {
            model["properties"][nth]["found"]["is"]
                .as_str()
                .unwrap()
                .to_owned()
        })
    };
    assert_eq!(found(&project), ["not_run", "not_run"]);
    keep(&project, SPEC);
    assert_eq!(found(&project), ["breaks", "holds"]);
    let contract = project.drawn("orders");
    assert_eq!(
        of_model(&contract),
        [(Needs::Broken, "A run of orders.qnt breaks one-order.")]
    );
    let before = project.tag("orders");
    let other = SPEC.replace("WITHIN = 30", "WITHIN = 31");
    project.write("contracts/orders/orders.qnt", &other);
    assert_ne!(project.tag("orders"), before);
    assert_eq!(found(&project), ["stale", "stale"]);
}

/// `paths` may name the folder of contracts, where what Quint found is
/// kept too.
#[test]
fn what_quint_found_makes_no_evidence_stale() {
    let mut contract = said();
    contract["paths"] = json!(["contracts", "src"]);
    let project = built(&contract);
    let watched = |project: &Project| project.drawn("orders").summary;
    let before = watched(&project);
    keep(&project, SPEC);
    assert_eq!(watched(&project), before);
    assert!(super::super::fresh::written_by_cox(
        &project.0,
        "contracts/orders/model/vals.jsonl"
    ));
}

#[test]
fn a_specification_is_read_only_as_a_file_of_the_project() {
    let project = built(&said());
    let spec = project.0.join("contracts/orders/orders.qnt");
    let outside = Project::with(&[("orders.qnt", SPEC)]);
    std::fs::remove_file(&spec).unwrap();
    std::os::unix::fs::symlink(outside.0.join("orders.qnt"), &spec).unwrap();
    let model = model_of(&project, "orders");
    assert_eq!(model["files"], json!([]));
    assert_eq!(model["problems"].as_array().unwrap().len(), 1);
}

#[test]
fn what_a_pair_names_that_is_nowhere_is_told() {
    let mut contract = said();
    contract["model"]["pairs"][0]["links"][0]["symbols"] = json!(["Order.none"]);
    contract["model"]["pairs"][0]["scenarios"] = json!(["none"]);
    let model = model_of(&built(&contract), "orders");
    assert_eq!(
        model["problems"],
        json!([
            "orders.qnt に `Order.none` がない（orders）",
            "契約にシナリオ `none` がない（orders）"
        ])
    );
}

#[test]
fn a_model_that_does_not_fit_the_contract_is_a_problem_of_it() {
    let project = built(&said());
    let problems = |edit: &dyn Fn(&mut Value)| {
        let mut contract = said();
        edit(&mut contract["model"]);
        project.write("contracts/orders/contract.json", &contract.to_string());
        project.problems("orders")
    };
    assert_eq!(
        problems(&|model| model["file"] = json!("../orders.qnt")),
        ["model.file is `../orders.qnt`: name a `.qnt` file of the contract's own folder"]
    );
    assert_eq!(
        problems(&|model| model["properties"]["none"] = json!("toldOnce")),
        ["model.properties names `none`, which is no invariant of the contract"]
    );
    assert_eq!(
        problems(
            &|model| model["pairs"][0]["links"][0]["code"] = json!([{ "code": "src/order.ts" }])
        ),
        [
            "model.pairs[0] (orders).links[0]: code: say a text of `src/order.ts` in `has`, or lines, \
          as `src/order.ts:22-26`"
        ]
    );
}

/// A contract of the pattern alone has the same told of the pattern's own
/// specification, and every text of it that is named is there.
#[test]
fn a_contract_of_a_pattern_is_told_by_the_patterns_own_specification() {
    let project = Project::with(&[("contracts/place-order/contract.json", PLACE_ORDER)]);
    let model = model_of(&project, "place-order");
    assert_eq!(model["problems"], json!([]));
    assert_eq!(
        (&model["kind"], &model["pattern"]),
        (&json!("library"), &json!("idempotent-retry"))
    );
    let properties = model["properties"].as_array().unwrap().iter();
    let vals: Vec<_> = properties.map(|one| one["val"].as_str().unwrap()).collect();
    assert_eq!(vals, ["atMostOnce", "onceAcknowledged", "matches"]);
    let window = model["pairs"].as_array().unwrap().iter();
    let window = window
        .clone()
        .find(|one| one["id"] == "server.dedup.window")
        .unwrap();
    assert_eq!(window["scenarios"], json!(["resend-late"]));
    assert_eq!(window["value"], "30000");
}

#[test]
fn a_contract_of_a_pattern_may_have_a_specification_of_its_own() {
    let own = edited(PLACE_ORDER, |contract| {
        contract["model"] = json!({
            "file": "orders.qnt", "main": "now",
            "properties": { "no-duplicate-order": "oneOrder" },
            "pairs": [{ "id": "judge", "symbols": ["isGivenAgain"], "switches": ["server.dedup.window"] }],
        });
    });
    let project = Project::with(&[
        ("contracts/place-order/contract.json", &own),
        ("contracts/place-order/orders.qnt", SPEC),
    ]);
    let model = model_of(&project, "place-order");
    assert_eq!(model["problems"], json!([]));
    assert_eq!(
        (&model["kind"], &model["pattern"]),
        (&json!("domain"), &json!("idempotent-retry"))
    );
    assert_eq!(model["pairs"][0]["scenarios"], json!(["resend-late"]));
    // It changes nothing that evidence is of.
    let plain = Project::with(&[("contracts/place-order/contract.json", PLACE_ORDER)]);
    let invariants = |project: &Project| {
        let of = project.drawn("place-order").invariants;
        of.into_iter()
            .map(|one| (one.id, one.says))
            .collect::<Vec<_>>()
    };
    assert_eq!(invariants(&project), invariants(&plain));
}

/// The examples people and agents write a model from read as one.
#[test]
fn what_is_documented_of_a_model_reads() {
    let documented = include_str!("../../../../../docs/configuration.md");
    let (_, section) = documented
        .split_once("### The Quint model of a contract\n")
        .unwrap();
    let (_, example) = section.split_once("```json\n").unwrap();
    let (example, _) = example.split_once("```").unwrap();
    let (_, of_format) = FORMAT.split_once("\n\"model\": {").unwrap();
    let (of_format, _) = of_format.split_once("\n}\n").unwrap();
    for model in [example.to_owned(), format!("\"model\": {{{of_format}\n}}")] {
        let contract = format!(
            r#"{{ "title": "Orders", "invariants": [{{ "id": "no-duplicate-order", "says": "One" }}], {model} }}"#
        );
        let project = Project::with(&[("contracts/orders/contract.json", &contract)]);
        let told = project.drawn("orders").model.unwrap();
        assert_eq!((told.pairs.len(), told.observed.len()), (1, 1));
    }
}
