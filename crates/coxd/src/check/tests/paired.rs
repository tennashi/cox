//! A contract whose own `model` names what is not there: its check is
//! refused, and says each thing, where a check of one run and a contract
//! with no model of its own go on as before.

use serde_json::{Value, json};

use super::*;
use crate::check::model::model_by;

const PLACE_ORDER: &str = include_str!("../../pattern/fixtures/place-order.json");

const SPEC: &str = "\
module orders {
  type Order = { key: int }
  var orders: Set[Order]
  action init = orders' = Set()
  action step = orders' = orders
  val oneOrder = orders.size() <= 1
}
module now { import orders.* }
";

const CODE: &str = "\
export interface Order {
  key: string;
}
export interface Draft {
  note: string;
}
";

const MAP: &str = r#"{
  "nodes": { "shop": { "name": "Shop" }, "orders": { "name": "Orders service" } },
  "top": { "center": "shop" },
  "levels": { "shop": { "box": [0, 0, 600, 300], "parts": { "orders": [300, 40] } } },
  "states": { "orders": { "name": "Orders table", "in": "orders" } }
}"#;

const HISTORIES: &str =
    "--history target/histories/lost-answer.jsonl target/histories/late-retry.jsonl";

const UNPAIRED: &str = "`model` in contracts/order/contract.json names what is not there, or is \
                        there more than once:";

fn model() -> Value {
    json!({
        "file": "order.qnt",
        "main": "now",
        "properties": { "one-order-per-key": "oneOrder" },
        "pairs": [{
            "id": "orders",
            "symbols": ["orders"],
            "see": [{ "node": "orders" }, { "state": "orders" }],
            "links": [{
                "says": "Its key",
                "quint": [{ "in": "Order", "has": "key: int" }],
                "code": [{ "code": "src/orders/service.ts", "has": "key: string" }],
            }],
        }],
    })
}

/// The order contract with a model of its own, as `edit` leaves it, the
/// model's file, the code and the Map that it names.
fn project(edit: impl FnOnce(&mut Value)) -> Project {
    let mut contract: Value = serde_json::from_str(CONTRACT).unwrap();
    contract["model"] = model();
    edit(&mut contract["model"]);
    let project = Project::order();
    project.write("contracts/order/contract.json", &contract.to_string());
    project.write("contracts/order/order.qnt", SPEC);
    project.write("src/orders/service.ts", CODE);
    project.write("maps/use.json", MAP);
    project
}

fn ran(project: &Project, line: &str) -> cli::Ran {
    cli::Program::COX.ran(&project.0, &args(line))
}

/// What the command line says of a check that is refused, which leaves
/// every file as it was.
fn refused(project: &Project, line: &str) -> String {
    let before = project.files();
    let ran = ran(project, line);
    assert_eq!((ran.status, ran.out.as_str()), (2, ""), "{}", ran.err);
    assert_eq!(project.files(), before);
    ran.err
}

/// `--model`, with no Quint to find: what it is refused for before it
/// looks for one, or that it got as far as looking.
fn modelled(project: &Project) -> String {
    model_by(&project.0, "order", &[]).unwrap_err().to_string()
}

const NO_QUINT: &str = "the model was not tried: it needs Quint: put `quint` on the PATH, or \
                        Node.js, whose `npx` fetches it";

#[test]
fn a_contract_whose_model_names_what_is_there_is_checked_as_one_with_no_model() {
    let plain = Project::order();
    let paired = project(|_| {});
    let line = format!("order {HISTORIES}");
    let (plain_ran, paired_ran) = (ran(&plain, &line), ran(&paired, &line));

    assert_eq!((paired_ran.status, paired_ran.err.as_str()), (1, ""));
    assert_eq!(paired_ran, plain_ran);
    let wrote = |project: &Project| -> Vec<String> {
        let names = project.names().into_iter();
        names.filter(|name| name.contains("/runs/")).collect()
    };
    assert_eq!(wrote(&paired), wrote(&plain));
    assert!(wrote(&paired).contains(&"contracts/order/runs/late-retry.check.json".to_owned()));
}

#[test]
fn a_text_of_the_code_that_is_gone_refuses_the_check_and_no_history_is_taken_in() {
    let project = project(|_| {});
    project.write(
        "src/orders/service.ts",
        &CODE.replace("key: string", "key: number"),
    );

    assert_eq!(
        refused(&project, &format!("order {HISTORIES}")),
        format!(
            "cox: {UNPAIRED}\n- `key: string` is not in src/orders/service.ts any more, for \
             orders\n"
        )
    );
    assert!(
        !project
            .names()
            .iter()
            .any(|name| name.ends_with(".check.json"))
    );
    assert_eq!(modelled(&project), NO_QUINT);

    // A run alone is judged by the contract's rules, whatever its model names.
    assert_eq!(ran(&project, "order/order-retry").status, 0);
}

#[test]
fn a_file_of_the_code_that_does_not_read_is_told_once_with_its_pairs() {
    let project = project(|model| {
        let mut other = model["pairs"][0].clone();
        other["id"] = json!("drafts");
        other["see"] = json!([]);
        model["pairs"].as_array_mut().unwrap().push(other);
    });
    std::fs::remove_file(project.0.join("src/orders/service.ts")).unwrap();

    assert_eq!(
        refused(&project, "order"),
        format!("cox: {UNPAIRED}\n- src/orders/service.ts is not there, for drafts, orders\n")
    );
}

#[test]
fn a_text_of_the_code_that_is_there_twice_is_refused_until_its_lines_are_said() {
    let twice = CODE.replace("note: string", "key: string");
    let project = project(|_| {});
    project.write("src/orders/service.ts", &twice);

    assert_eq!(
        refused(&project, "order"),
        format!(
            "cox: {UNPAIRED}\n- `key: string` is in src/orders/service.ts 2 times, for orders: \
             say its lines, as `src/orders/service.ts:22-26`\n"
        )
    );

    let project = self::project(|model| {
        model["pairs"][0]["links"][0]["code"][0]["code"] = json!("src/orders/service.ts:4-6");
    });
    project.write("src/orders/service.ts", &twice);
    assert_eq!(ran(&project, "order"), ran(&Project::order(), "order"));
}

#[test]
fn what_the_model_does_not_have_refuses_the_check_and_the_model_before_quint_is_looked_for() {
    let project = project(|model| {
        model["pairs"][0]["links"][0]["quint"] = json!(["key: str"]);
    });
    project.write(
        "contracts/order/order.qnt",
        &SPEC.replace("oneOrder", "singleOrder"),
    );
    let problems = "\n- order.qnt has no `oneOrder`, which is to say one-order-per-key\n- `key: \
                    str` is not in order.qnt, for orders";

    assert_eq!(
        refused(&project, "order"),
        format!("cox: {UNPAIRED}{problems}\n")
    );
    assert_eq!(modelled(&project), format!("{UNPAIRED}{problems}"));
    assert_eq!(
        refused(&project, "order --model"),
        format!("cox: {UNPAIRED}{problems}\n")
    );
}

/// A scene that is no module of the model, one listed twice and the main
/// module among them are told before Quint is looked for, as a `val`
/// that is not there is.
#[test]
fn scenes_that_are_no_modules_to_run_refuse_the_model() {
    let listed = |scenes: Value| {
        let project = project(|model| model["scenes"] = scenes);
        modelled(&project)
    };
    assert_eq!(
        listed(json!([{ "module": "orders", "says": "Any" }])),
        NO_QUINT
    );
    assert_eq!(
        listed(
            json!([{ "module": "calm" }, { "module": "orders" }, { "module": "orders" },
                      { "module": "now" }])
        ),
        format!(
            "{UNPAIRED}\n- order.qnt has no module `calm`, which model.scenes lists\n- \
             model.scenes lists `orders` twice\n- model.scenes lists `now`, the main module, \
             which is run without being listed"
        )
    );
    let project = project(|model| model["scenes"] = json!([{ "module": "calm" }]));
    assert_eq!(
        refused(&project, "order --model"),
        format!("cox: {UNPAIRED}\n- order.qnt has no module `calm`, which model.scenes lists\n")
    );
}

/// A state to reach that is of no property with a `val`, or that is no
/// `val` of the model, is told before Quint is looked for.
#[test]
fn states_to_reach_that_are_not_there_refuse_the_model() {
    let listed = |reaches: Value| {
        let project = project(|model| model["reaches"] = reaches);
        project.write(
            "contracts/order/order.qnt",
            &SPEC.replace(
                "}\nmodule now",
                "  val hasOrder = orders.size() > 0\n}\nmodule now",
            ),
        );
        project
    };
    let id = model()["properties"]
        .as_object()
        .unwrap()
        .keys()
        .next()
        .unwrap()
        .clone();
    assert_eq!(modelled(&listed(json!({ &id: ["hasOrder"] }))), NO_QUINT);
    let problems = format!(
        "\n- model.reaches names `no-such`, which model.properties has no `val` for\n- \
         order.qnt has no `val isGone`, which {id} is to reach"
    );
    let project = listed(json!({ &id: ["isGone"], "no-such": ["hasOrder"] }));
    assert_eq!(modelled(&project), format!("{UNPAIRED}{problems}"));
    assert_eq!(
        refused(&project, "order --model"),
        format!("cox: {UNPAIRED}{problems}\n")
    );

    let in_scene = |scene: &str| json!({ &id: [{ "val": "hasOrder", "scene": scene }] });
    assert_eq!(modelled(&listed(in_scene("now"))), NO_QUINT);
    let project = listed(in_scene("calm"));
    assert_eq!(
        refused(&project, "order --model"),
        format!(
            "cox: {UNPAIRED}\n- model.reaches.{id} has `hasOrder` in the scene `calm`, which is \
             neither model.main nor a module of model.scenes\n"
        )
    );
}

/// [`SPEC`] with its type in a file of its own, which it imports.
const OF_TWO: &str = "\
module orders {
  import types.* from \"./lib/types\"
  var orders: Set[Order]
  action init = orders' = Set()
  action step = orders' = orders
  val oneOrder = orders.size() <= 1
}
module now { import orders.* }
";
const TYPES: &str = "module types {\n  type Order = { key: int }\n}\n";

#[test]
fn what_the_model_names_in_a_file_it_imports_is_there() {
    let plain = Project::order();
    let paired = project(|_| {});
    paired.write("contracts/order/order.qnt", OF_TWO);
    paired.write("contracts/order/lib/types.qnt", TYPES);
    let line = format!("order {HISTORIES}");
    let (plain_ran, paired_ran) = (ran(&plain, &line), ran(&paired, &line));

    assert_eq!((paired_ran.status, paired_ran.err.as_str()), (1, ""));
    assert_eq!(paired_ran, plain_ran);
    assert_eq!(modelled(&paired), NO_QUINT);
}

#[test]
fn an_import_that_does_not_read_refuses_the_check_and_the_model_before_quint_is_looked_for() {
    let circle = TYPES.replace("{\n", "{\n  import orders.* from \"../order\"\n");
    for (spec, types, problem) in [
        (
            OF_TWO.to_owned(),
            Some(circle),
            "the files of the model import each other in a circle: order.qnt → lib/types.qnt → \
             order.qnt",
        ),
        (
            OF_TWO.to_owned(),
            None,
            "lib/types.qnt is not there (order.qnt imports it)",
        ),
        (
            OF_TWO.replace("./lib/types", "../../../types"),
            Some(TYPES.to_owned()),
            "\"../../../types\" leads out of the project, so it is not read (order.qnt imports it)",
        ),
    ] {
        let project = project(|_| {});
        project.write("contracts/order/order.qnt", &spec);
        if let Some(types) = types {
            project.write("contracts/order/lib/types.qnt", &types);
        }
        // Only that: with no file read, nothing else of the model is told.
        let told = format!("{UNPAIRED}\n- {problem}");
        assert_eq!(refused(&project, "order"), format!("cox: {told}\n"));
        assert_eq!(modelled(&project), told);
        assert_eq!(refused(&project, "order --model"), format!("cox: {told}\n"));
    }
}

#[test]
fn what_the_map_does_not_have_refuses_the_check_and_not_the_model() {
    let project = project(|model| {
        model["pairs"][0]["see"] = json!([
            { "node": "billing" },
            { "state": "invoices" },
            { "line": ["orders", "billing"] },
        ]);
    });

    assert_eq!(
        refused(&project, "order"),
        format!(
            "cox: {UNPAIRED}\n- the Map has no node `billing`, for orders\n- the Map has no \
             state `invoices`, for orders\n- the Map has no line `orders` → `billing`, for \
             orders\n"
        )
    );
    assert_eq!(modelled(&project), NO_QUINT);
}

#[test]
fn everything_that_is_not_there_is_told_at_once_with_the_runs_that_cannot_be_checked() {
    let project = project(|model| {
        model["pairs"][0]["see"] = json!([{ "state": "invoices" }]);
        model["properties"]["one-order-per-key"] = json!("singleOrder");
    });
    project.write("src/orders/service.ts", "");
    project.write("contracts/order/runs/broken.json", "{");

    let model = format!(
        "cox: {UNPAIRED}\n- `key: string` is not in src/orders/service.ts any more, for \
         orders\n- order.qnt has no `singleOrder`, which is to say one-order-per-key\n- the Map \
         has no state `invoices`, for orders\n"
    );
    let refused = refused(&project, "order");
    let run = "contracts/order/runs/broken.json does not read:\n- ";
    assert!(refused.starts_with(&format!("{model}{run}")), "{refused}");

    // With no run to check, that is told beside it.
    let runs = project.0.join("contracts/order/runs");
    std::fs::remove_dir_all(runs).unwrap();
    let refused = self::refused(&project, "order");
    let none = "the contract order has no run in contracts/order/runs/ to check";
    assert!(refused.starts_with(&format!("{model}{none}")), "{refused}");
}

#[test]
fn a_contract_with_no_model_of_its_own_is_never_refused_for_one() {
    // A pattern's own model names code that is not there.
    let project = Project::with(&[("contracts/place-order/contract.json", PLACE_ORDER)]);
    let none = ran(&project, "place-order").err;
    assert!(
        none.starts_with("cox: the contract place-order has no run in "),
        "{none}"
    );
    assert_eq!(
        model_by(&project.0, "place-order", &[])
            .unwrap_err()
            .to_string(),
        NO_QUINT
    );
}

/// [`project`] whose model says what a contract may of its objects, as
/// `edit` leaves it.
fn of_objects(edit: impl FnOnce(&mut Value)) -> Project {
    project(|model| {
        model["pairs"][0]["links"][0]["code"][0]["until"] = json!("}");
        model["stores"] = json!([{ "id": "table", "says": "The table of drafts",
            "code": [{ "code": "src/orders/service.ts", "has": "export interface Draft {" }] }]);
        model["outside"] = json!([{ "id": "draft", "object": "Order", "kind": "outside",
            "says": "A draft is kept", "like": "step",
            "code": [{ "code": "src/orders/service.ts", "has": "note: string" }] }]);
        edit(model);
    })
}

#[test]
fn what_a_model_says_of_its_objects_that_is_there_is_checked_as_one_with_no_model() {
    let line = format!("order {HISTORIES}");
    let (plain, paired) = (
        ran(&Project::order(), &line),
        ran(&of_objects(|_| {}), &line),
    );
    assert_eq!((paired.status, paired.err.as_str()), (1, ""));
    assert_eq!(paired, plain);
}

#[test]
fn a_text_of_the_code_that_an_object_names_and_is_gone_refuses_the_check() {
    for (gone, problem) in [
        (
            ("note: string", "note: number"),
            "`note: string` is not in src/orders/service.ts any more, for draft",
        ),
        (
            ("interface Draft", "interface Sketch"),
            "`export interface Draft {` is not in src/orders/service.ts any more, for table",
        ),
        // The text is there, and no line near below it ends it.
        (
            ("}\n", "]\n"),
            "no line of src/orders/service.ts begins with `}` in the 40 after `key: string`, for \
             orders",
        ),
    ] {
        let project = of_objects(|_| {});
        project.write("src/orders/service.ts", &CODE.replace(gone.0, gone.1));

        assert_eq!(
            refused(&project, &format!("order {HISTORIES}")),
            format!("cox: {UNPAIRED}\n- {problem}\n")
        );
        // The model is tried all the same: it reads none of the code.
        assert_eq!(modelled(&project), NO_QUINT);
    }
}

#[test]
fn an_object_that_the_model_does_not_have_refuses_the_check_and_the_model() {
    let project = of_objects(|model| {
        model["outside"][0]["object"] = json!("Draft");
        model["outside"][0]["like"] = json!("save");
    });
    let problems = "\n- order.qnt has no object `Draft`, for draft\n- order.qnt has no action \
                    `save`, for draft";

    assert_eq!(
        refused(&project, "order"),
        format!("cox: {UNPAIRED}{problems}\n")
    );
    assert_eq!(modelled(&project), format!("{UNPAIRED}{problems}"));
}
