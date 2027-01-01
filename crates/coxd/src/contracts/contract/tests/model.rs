//! What the page is told of a contract's Quint model: one of its own and
//! its pattern's, beside the code, and what of it needs attention.

use super::*;
use crate::contracts::contract::{ValRan, ValSeeks, vals_of, vals_written};
use crate::contracts::pattern::Tried;
use crate::map::ael::tests::inspected_with;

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
                  "see": [{ "state": "orders::accepted" }],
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
    let project = Project::mapped(&[
        ("contracts/orders/contract.json", &contract.to_string()),
        ("contracts/orders/orders.qnt", SPEC),
        ("src/order.ts", CODE),
        ("lib/view.ts", "export const told = () => told();\n"),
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
        ending: None,
        distinct_states: None,
        checker: None,
        val: val.to_owned(),
        scene: None,
        off: None,
        of: ValRan::sum(&[("orders.qnt".to_owned(), text.to_owned())], "now"),
        breaks,
        tried: Tried { runs: 10, steps: 5 },
        steps: Vec::new(),
        itf: None,
        seeks: ValSeeks::Break,
        reached: false,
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
fn the_specification_and_the_code_paired_with_it_are_told_with_their_colors() {
    let project = built(&said());
    let code = CODE.replace("id: string", "/* \u{1f600} */ id: string");
    project.write("src/order.ts", &code);
    let model = model_of(&project, "orders");
    let file = &model["files"][0];
    let (lines, colors) = (&file["lines"], file["colors"].as_array().unwrap());
    assert_eq!(colors.len(), lines.as_array().unwrap().len());
    assert_eq!(colors[0], json!([[0, 30, "comment"]]));
    assert_eq!(colors[1][0], json!([0, 6, "keyword"]));

    let lines = model["sources"][0]["lines"].as_array().unwrap();
    let id = lines.iter().find(|line| line["n"] == 2).unwrap();
    let colors = id["colors"].as_array().unwrap();
    assert_eq!(colors[0], json!([2, 10, "comment"]));
    // What a field of an interface is, which the line alone is not.
    assert!(colors.contains(&json!([11, 13, "property"])), "{id}");
    assert!(colors.contains(&json!([15, 21, "type.builtin"])), "{id}");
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
        json!(["orders.qnt has no `oneOrder`, which is to say one-order"])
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

/// The page and `show_contract` are told the actions of the run that
/// breaks a property, each with what it picked and what it changed.
#[test]
fn the_actions_of_a_run_that_breaks_a_property_are_told() {
    let project = built(&said());
    let steps = json!([
        { "action": "init", "changes": { "orders": "Set()", "view": "Waiting" } },
        { "action": "receive", "picks": { "id": "1" }, "changes": { "orders": "Set(1)" } },
        { "action": "" },
    ]);
    let ran = ValRan {
        ending: None,
        distinct_states: None,
        checker: None,
        val: "oneOrder".to_owned(),
        scene: None,
        off: None,
        of: ValRan::sum(&[("orders.qnt".to_owned(), SPEC.to_owned())], "now"),
        breaks: true,
        tried: Tried { runs: 10, steps: 5 },
        steps: serde_json::from_value(steps.clone()).unwrap(),
        itf: Some("now.oneOrder".to_owned()),
        seeks: ValSeeks::Break,
        reached: false,
    };
    let file = vals_of(&project.0.join("contracts/orders"));
    std::fs::create_dir_all(file.parent().unwrap()).unwrap();
    std::fs::write(file, vals_written(&[ran])).unwrap();

    let model = model_of(&project, "orders");
    assert_eq!(model["properties"][0]["found"]["steps"], steps);
    let contract = project.drawn("orders");
    let broken = contract
        .attention
        .iter()
        .find(|one| one.kind == Needs::Broken);
    assert_eq!(
        broken.unwrap().detail.as_deref(),
        Some(
            "one-order in 2 steps: receive → (unnamed). It is a run of the model, which shows \
             nothing of the code."
        )
    );
}

/// What was found of a property in each scene is told beside what was
/// found in the main module: a break in a scene alone breaks the
/// property, each break is told with its scene and its actions, and a
/// scene that was not run is told as that.
#[test]
fn a_property_is_told_what_was_found_of_it_in_each_scene() {
    let mut contract = said();
    contract["model"]["scenes"] = json!([
        { "module": "calm", "says": "A calm day" }, { "module": "lost" }, { "module": "late" },
    ]);
    let spec = format!("{SPEC}module calm {{ }}\nmodule lost {{ }}\nmodule late {{ }}\n");
    let project = built(&contract);
    project.write("contracts/orders/orders.qnt", &spec);
    let steps = json!([{ "action": "init" }, { "action": "receive" }, { "action": "receive" }]);
    let ran = |scene: Option<&str>, breaks: bool| ValRan {
        ending: None,
        distinct_states: None,
        checker: None,
        val: "oneOrder".to_owned(),
        scene: scene.map(str::to_owned),
        off: None,
        of: ValRan::sum(
            &[("orders.qnt".to_owned(), spec.clone())],
            scene.unwrap_or("now"),
        ),
        breaks,
        tried: Tried { runs: 10, steps: 5 },
        steps: if breaks {
            serde_json::from_value(steps.clone()).unwrap()
        } else {
            Vec::new()
        },
        itf: None,
        seeks: ValSeeks::Break,
        reached: false,
    };
    let all = [
        ran(None, false),
        ran(Some("calm"), false),
        ran(Some("lost"), true),
    ];
    let file = vals_of(&project.0.join("contracts/orders"));
    std::fs::create_dir_all(file.parent().unwrap()).unwrap();
    std::fs::write(file, vals_written(&all)).unwrap();

    let model = model_of(&project, "orders");
    assert_eq!(model["problems"], json!([]));
    let one = &model["properties"][0];
    assert_eq!(
        (&one["found"]["is"], &one["status"]),
        (&json!("holds"), &json!("broken"))
    );
    let scenes: Vec<(&str, &str, &str)> = (one["scenes"].as_array().unwrap().iter())
        .map(|scene| {
            let text = |key: &str| scene[key].as_str().unwrap();
            (
                text("module"),
                text("says"),
                scene["found"]["is"].as_str().unwrap(),
            )
        })
        .collect();
    assert_eq!(
        scenes,
        [
            ("calm", "A calm day", "holds"),
            ("lost", "lost", "breaks"),
            ("late", "late", "not_run")
        ]
    );
    assert_eq!(one["scenes"][1]["found"]["steps"], steps);

    let contract = project.drawn("orders");
    let of = |kind: Needs| contract.attention.iter().find(|one| one.kind == kind);
    let broken = of(Needs::Broken).unwrap();
    assert_eq!(broken.says, "A run of orders.qnt breaks one-order.");
    assert_eq!(
        broken.detail.as_deref(),
        Some(
            "one-order breaks in lost, in 2 steps: receive → receive. It is a run of the model, \
             which shows nothing of the code."
        )
    );
    let mut all = contract.attention.iter();
    assert!(
        all.any(|one| one.says == "orders.qnt was not tried for one-order and told-once."),
        "{:?}",
        of_model(&contract)
    );
}

/// The scenes of a contract that are no modules to run are problems of
/// its model.
#[test]
fn a_scene_that_is_no_module_to_run_is_a_problem() {
    let mut contract = said();
    contract["model"]["scenes"] =
        json!([{ "module": "calm" }, { "module": "calm" }, { "module": "now" }]);
    let model = model_of(&built(&contract), "orders");
    assert_eq!(
        model["problems"],
        json!([
            "orders.qnt has no module `calm`, which model.scenes lists",
            "model.scenes lists `calm` twice",
            "model.scenes lists `now`, the main module, which is run without being listed",
        ])
    );
}

/// [`SPEC`], with a `val` for a state in which there is an order, and
/// one for a state in which someone is told.
fn spec_with_states() -> String {
    let states = "  val hasOrder = orders.size() > 0\n  val isTold = view == Told\n}\nmodule now";
    SPEC.replace("}\nmodule now", states)
}

/// What is wrong with `model.reaches` is a problem of the model: a
/// property with no `val`, a name that is no `val` of the specification,
/// and a property's own `val`.
#[test]
fn a_state_to_reach_that_is_no_val_of_its_own_is_a_problem() {
    let mut contract = said();
    contract["model"]["reaches"] = json!({
        "one-order": ["hasOrder", "isGone", "receive", "toldOnce"],
        "no-such": ["isTold"],
    });
    let project = built(&contract);
    project.write("contracts/orders/orders.qnt", &spec_with_states());
    assert_eq!(
        model_of(&project, "orders")["problems"],
        json!([
            "model.reaches names `no-such`, which model.properties has no `val` for",
            "orders.qnt has no `val isGone`, which one-order is to reach",
            "orders.qnt has no `val receive`, which one-order is to reach",
            "model.reaches.one-order has `toldOnce`, which model.properties names: a state to reach is \
             said by a `val` of its own",
        ])
    );
    let invalid = |reaches: Value| {
        let mut contract = said();
        contract["model"]["reaches"] = reaches;
        let told = built(&contract).told("orders");
        matches!(told, Told::Invalid { .. })
    };
    assert!(invalid(json!({ "one-order": ["has order"] })));
    assert!(invalid(json!({ "one-order": "hasOrder" })));
}

/// A state may be listed for one scene, which is to be a module that is
/// run: the main one, or one of `scenes`.
#[test]
fn a_state_listed_for_a_scene_that_is_not_run_is_a_problem() {
    let listed = |reaches: Value| {
        let mut contract = said();
        contract["model"]["scenes"] = json!([{ "module": "calm" }]);
        contract["model"]["reaches"] = reaches;
        let project = built(&contract);
        let spec = format!("{}module calm {{ }}\n", spec_with_states());
        project.write("contracts/orders/orders.qnt", &spec);
        project
    };
    let in_scene = |scene: &str| json!({ "val": "hasOrder", "scene": scene });
    let project = listed(json!({ "one-order": ["isTold", in_scene("calm"), in_scene("now")] }));
    assert_eq!(model_of(&project, "orders")["problems"], json!([]));
    let project = listed(json!({ "one-order": [in_scene("lost"), in_scene("orders")] }));
    assert_eq!(
        model_of(&project, "orders")["problems"],
        json!([
            "model.reaches.one-order has `hasOrder` in the scene `lost`, which is neither model.main \
             nor a module of model.scenes",
            "model.reaches.one-order has `hasOrder` in the scene `orders`, which is neither \
             model.main nor a module of model.scenes",
        ])
    );
    let invalid = |reach: Value| {
        let told = listed(json!({ "one-order": [reach] })).told("orders");
        matches!(told, Told::Invalid { .. })
    };
    assert!(invalid(json!({ "val": "hasOrder" })), "no scene");
    assert!(invalid(json!({ "scene": "calm" })), "no val");
    assert!(invalid(json!({ "val": "hasOrder", "scene": "a calm day" })));
    assert!(invalid(
        json!({ "val": "hasOrder", "scene": "calm", "module": "calm" })
    ));
}

/// A state listed for a scene is told in that scene alone, where the
/// property breaks too, beside the run that breaks it; one that no run
/// comes to there is told as what is not verified.
#[test]
fn a_state_listed_for_a_scene_is_told_there_though_the_property_breaks() {
    let mut contract = said();
    contract["model"]["scenes"] = json!([{ "module": "calm" }, { "module": "lost" }]);
    contract["model"]["reaches"] = json!({
        "one-order": ["isTold", { "val": "hasOrder", "scene": "lost" }],
        "told-once": [{ "val": "isTold", "scene": "calm" }],
    });
    let spec = format!(
        "{}module calm {{ }}\nmodule lost {{ }}\n",
        spec_with_states()
    );
    let project = built(&contract);
    project.write("contracts/orders/orders.qnt", &spec);
    let mut lines = Vec::new();
    for scene in [None, Some("calm"), Some("lost")] {
        let broke = scene == Some("lost");
        lines.push(line_of(&spec, "oneOrder", scene, broke, None));
        lines.push(line_of(&spec, "toldOnce", scene, false, None));
    }
    lines.push(line_of(&spec, "isTold", None, false, Some(true)));
    lines.push(line_of(&spec, "isTold", Some("calm"), false, Some(true)));
    let reached = line_of(&spec, "hasOrder", Some("lost"), false, Some(true));
    lines.push(reached.clone());
    keep_lines(&project, &lines);

    let model = model_of(&project, "orders");
    assert_eq!(model["problems"], json!([]));
    let (one, told) = (&model["properties"][0], &model["properties"][1]);
    let walk = json!([{ "action": "init" }, { "action": "receive", "picks": { "id": "1" } }]);
    let is_told = json!([{ "val": "isTold", "is": "reached", "steps": walk }]);
    assert_eq!(one["found"]["reaches"], is_told);
    assert_eq!(one["scenes"][0]["found"]["reaches"], is_told);
    assert_eq!(one["scenes"][1]["found"]["is"], "breaks");
    assert_eq!(
        one["scenes"][1]["found"]["reaches"],
        json!([{ "val": "hasOrder", "is": "reached", "steps": walk }]),
        "the state listed for the scene, and not the one of where it holds"
    );
    assert_eq!(
        one["scenes"][1]["found"]["steps"], walk,
        "the run that breaks"
    );
    assert_eq!(told["found"].get("reaches"), None, "it is of calm alone");
    assert_eq!(told["scenes"][0]["found"]["reaches"], is_told);
    assert_eq!(told["scenes"][1]["found"].get("reaches"), None);
    let drawn = project.drawn("orders");
    let mut all = drawn.attention.iter();
    assert!(
        !all.any(|one| one.says.contains("reaches") || one.says.contains("was not tried")),
        "{:?}",
        of_model(&drawn)
    );

    // No run comes to it in the scene it is listed for.
    let at = lines.iter().position(|line| *line == reached).unwrap();
    lines[at] = line_of(&spec, "hasOrder", Some("lost"), false, Some(false));
    keep_lines(&project, &lines);
    let drawn = project.drawn("orders");
    let warned = (drawn.attention.iter())
        .find(|one| one.says.starts_with("No run of"))
        .expect("the state no run reaches is told");
    assert_eq!(warned.kind, Needs::Unverified);
    assert_eq!(warned.at, ["one-order"]);
    assert!(
        (warned.detail.as_deref().unwrap()).starts_with(
            "No run reaches `hasOrder` in the scene one-order lists it for, which one-order \
             breaks in. It may hold"
        ),
        "{warned:?}"
    );

    // Not looked for yet, as by a Cox that looked only where it holds.
    lines.remove(at);
    keep_lines(&project, &lines);
    assert_eq!(
        model_of(&project, "orders")["properties"][0]["scenes"][1]["found"]["reaches"],
        json!([{ "val": "hasOrder", "is": "not_run" }])
    );
    let drawn = project.drawn("orders");
    let mut all = drawn.attention.iter();
    assert!(
        all.any(|one| one.says == "orders.qnt was not tried for one-order."),
        "{:?}",
        of_model(&drawn)
    );
}

/// A line of what was found of `val` in `scene`, of the specification
/// `spec`: of a search for a run that reaches it, where `reached` says
/// whether one did, and else of one for a run that breaks it.
fn line_of(
    spec: &str,
    val: &str,
    scene: Option<&str>,
    breaks: bool,
    reached: Option<bool>,
) -> ValRan {
    let walk = json!([{ "action": "init" }, { "action": "receive", "picks": { "id": "1" } }]);
    let files = [("orders.qnt".to_owned(), spec.to_owned())];
    ValRan {
        ending: None,
        distinct_states: None,
        checker: None,
        val: val.to_owned(),
        scene: scene.map(str::to_owned),
        off: None,
        seeks: if reached.is_some() {
            ValSeeks::Reach
        } else {
            ValSeeks::Break
        },
        of: ValRan::sum(&files, scene.unwrap_or("now")),
        breaks,
        reached: reached == Some(true),
        tried: Tried { runs: 10, steps: 5 },
        steps: if breaks || reached == Some(true) {
            serde_json::from_value(walk).unwrap()
        } else {
            Vec::new()
        },
        itf: None,
    }
}

/// Keeps `lines` as what was found of the contract of `project`.
fn keep_lines(project: &Project, lines: &[ValRan]) {
    let file = vals_of(&project.0.join("contracts/orders"));
    std::fs::create_dir_all(file.parent().unwrap()).unwrap();
    std::fs::write(file, vals_written(lines)).unwrap();
}

/// A property that holds is told each state it speaks of that a run
/// came to, with that run, and each that none came to; one that breaks
/// is told none. A state that no module comes to is told as a warning,
/// and breaks nothing.
#[test]
fn a_property_that_holds_is_told_the_states_it_speaks_of_that_are_reached() {
    let mut contract = said();
    contract["model"]["scenes"] = json!([{ "module": "calm" }, { "module": "lost" }]);
    contract["model"]["reaches"] = json!({
        "one-order": ["hasOrder", "isTold"], "told-once": ["isTold"],
    });
    let spec = format!(
        "{}module calm {{ }}\nmodule lost {{ }}\n",
        spec_with_states()
    );
    let project = built(&contract);
    project.write("contracts/orders/orders.qnt", &spec);
    let mut lines = Vec::new();
    for scene in [None, Some("calm"), Some("lost")] {
        let broke = scene == Some("lost");
        lines.push(line_of(&spec, "oneOrder", scene, broke, None));
        lines.push(line_of(&spec, "toldOnce", scene, false, None));
        lines.push(line_of(&spec, "isTold", scene, false, Some(false)));
    }
    lines.push(line_of(&spec, "hasOrder", None, false, Some(true)));
    lines.push(line_of(&spec, "hasOrder", Some("calm"), false, Some(false)));
    keep_lines(&project, &lines);

    let model = model_of(&project, "orders");
    assert_eq!(model["problems"], json!([]));
    let one = &model["properties"][0];
    let walk = json!([{ "action": "init" }, { "action": "receive", "picks": { "id": "1" } }]);
    assert_eq!(
        one["found"]["reaches"],
        json!([{ "val": "hasOrder", "is": "reached", "steps": walk },
               { "val": "isTold", "is": "unreached" }])
    );
    assert_eq!(
        one["scenes"][0]["found"]["reaches"],
        json!([{ "val": "hasOrder", "is": "unreached" }, { "val": "isTold", "is": "unreached" }])
    );
    assert_eq!(one["scenes"][1]["found"]["is"], "breaks");
    assert_eq!(one["scenes"][1]["found"].get("reaches"), None);
    assert_eq!(model["properties"][1]["status"], "not_verified");

    let contract = project.drawn("orders");
    let mut unreached = (contract.attention.iter())
        .filter(|one| one.says.starts_with("No run of orders.qnt reaches"));
    let warned = unreached.next().expect("the state no run reaches is told");
    assert_eq!(warned.kind, Needs::Unverified);
    assert_eq!(
        warned.says,
        "No run of orders.qnt reaches a state listed for one-order and told-once."
    );
    assert_eq!(warned.at, ["one-order", "told-once"]);
    assert_eq!(
        warned.detail.as_deref(),
        Some(
            "one-order holds, but no run reaches `isTold` in any module it holds in. told-once \
             holds, but no run reaches `isTold` in any module it holds in. It may hold only \
             because what it speaks of never happens: give the model a way there. It is a \
             warning, and no break."
        )
    );
    let mut all = contract.attention.iter();
    assert!(
        !all.any(|one| one.says.contains("was not tried")),
        "{:?}",
        of_model(&contract)
    );
}

/// Of a contract with no scenes, a state that no run comes to is told
/// too; and one that was not looked for yet, as when the contract came
/// to list it after its model was tried, is told as not tried.
#[test]
fn a_state_the_main_module_alone_does_not_reach_is_told() {
    let mut contract = said();
    contract["model"]["reaches"] = json!({ "told-once": ["isTold"] });
    let spec = spec_with_states();
    let project = built(&contract);
    project.write("contracts/orders/orders.qnt", &spec);
    let lines = [
        line_of(&spec, "oneOrder", None, false, None),
        line_of(&spec, "toldOnce", None, false, None),
        line_of(&spec, "isTold", None, false, Some(false)),
    ];
    keep_lines(&project, &lines);
    let contract = project.drawn("orders");
    let warned = (contract.attention.iter())
        .find(|one| one.says.starts_with("No run of"))
        .unwrap();
    assert_eq!(
        warned.says,
        "No run of orders.qnt reaches a state listed for told-once."
    );
    assert!(
        (warned.detail.as_deref().unwrap())
            .starts_with("told-once holds, but no run reaches `isTold`. It may hold"),
        "{warned:?}"
    );

    keep_lines(&project, &lines[..2]);
    let model = model_of(&project, "orders");
    assert_eq!(
        model["properties"][1]["found"]["reaches"],
        json!([{ "val": "isTold", "is": "not_run" }])
    );
    let contract = project.drawn("orders");
    let mut all = contract.attention.iter();
    assert!(
        all.any(|one| one.says == "orders.qnt was not tried for told-once."),
        "{:?}",
        of_model(&contract)
    );
}

/// [`SPEC`], with a switch that `receive` asks for, one that no
/// operation has, and a scene that gives the first `true` too.
fn spec_with_switches() -> String {
    SPEC.replace(
        "  const WITHIN: int\n",
        "  const WITHIN: int\n  const DEDUP: bool\n  const NOOP: bool\n",
    )
    .replace(
        "    not(isGivenAgain(0, 9)),\n",
        "    not(isGivenAgain(0, 9)),\n    DEDUP implies orders == Set(),\n",
    )
    .replace(
        "}\nmodule now { import orders(WITHIN = 30).* }\n",
        "  val calm = NOOP implies true\n}\nmodule now { import orders(WITHIN = 30, DEDUP = \
             true, NOOP = true).* }\nmodule lost { import orders(WITHIN = 30, DEDUP = true, NOOP \
             = false).* }\n",
    )
}

/// [`line_of`] a search for a run that breaks `val` with `switch` off.
fn off_line(spec: &str, switch: &str, val: &str, scene: Option<&str>, breaks: bool) -> ValRan {
    ValRan {
        ending: None,
        distinct_states: None,
        checker: None,
        off: Some(switch.to_owned()),
        ..line_of(spec, val, scene, breaks, None)
    }
}

/// A switch is told with what turning it off alone came to, and a
/// property with the switches it breaks without and those an operation
/// of it has. One that nothing breaks without needs attention, as what
/// is not verified, and breaks nothing.
#[test]
fn a_switch_is_told_by_what_breaks_with_it_off_alone() {
    let mut contract = said();
    contract["model"]["scenes"] = json!([{ "module": "lost", "says": "The answer is lost" }]);
    let spec = spec_with_switches();
    let project = built(&contract);
    project.write("contracts/orders/orders.qnt", &spec);
    let mut lines = Vec::new();
    for scene in [None, Some("lost")] {
        lines.push(line_of(&spec, "oneOrder", scene, false, None));
        lines.push(line_of(&spec, "toldOnce", scene, scene.is_some(), None));
    }
    lines.extend([
        off_line(&spec, "DEDUP", "oneOrder", None, false),
        off_line(&spec, "DEDUP", "toldOnce", None, false),
        off_line(&spec, "DEDUP", "oneOrder", Some("lost"), true),
        off_line(&spec, "NOOP", "oneOrder", None, false),
        off_line(&spec, "NOOP", "toldOnce", None, false),
    ]);
    keep_lines(&project, &lines);

    let model = model_of(&project, "orders");
    assert_eq!(model["problems"], json!([]));
    let walk = json!([{ "action": "init" }, { "action": "receive", "picks": { "id": "1" } }]);
    assert_eq!(
        model["switches"],
        json!([
            { "name": "DEDUP", "is": "guards",
              "breaks": [{ "property": "one-order", "val": "oneOrder", "module": "lost",
                           "steps": walk }] },
            { "name": "NOOP", "is": "idle", "breaks": [] },
        ])
    );
    let (one, told) = (&model["properties"][0], &model["properties"][1]);
    assert_eq!(
        one["found"]["is"], "holds",
        "it breaks with the switch off alone"
    );
    assert_eq!(one["scenes"][0]["found"]["is"], "holds");
    assert_eq!(one["status"], "not_verified");
    assert_eq!(
        one["switches"],
        json!([{ "name": "DEDUP", "is": "guards",
                 "breaks": [{ "module": "lost", "says": "The answer is lost", "steps": walk }] }]),
        "NOOP is of no operation of it: {}",
        one["operations"]
    );
    assert_eq!(
        told.get("switches"),
        None,
        "DEDUP guards another property, though an operation of this one has it: {}",
        told["operations"]
    );

    let drawn = project.drawn("orders");
    let idle: Vec<_> = (drawn.attention.iter())
        .filter(|one| one.says.contains("off."))
        .collect();
    let [idle] = idle[..] else {
        panic!("{:?}", of_model(&drawn));
    };
    assert_eq!(idle.kind, Needs::Unverified);
    assert_eq!(
        idle.says,
        "No property of orders.qnt breaks with `NOOP` off."
    );
    assert!(
        idle.detail
            .as_deref()
            .unwrap()
            .ends_with("It is a warning, and no break."),
        "{idle:?}"
    );
    let mut all = drawn.attention.iter();
    assert!(
        !all.any(|one| one.says.contains("was not tried")),
        "{:?}",
        of_model(&drawn)
    );
}

/// A property that breaks without a switch in one module is not tried
/// without it in those after, and is not told as not tried for that; one
/// that the switch is not known to guard is.
#[test]
fn a_property_a_switch_guards_is_not_untried_where_it_was_left_out() {
    let mut contract = said();
    contract["model"]["scenes"] = json!([{ "module": "lost" }]);
    let spec = spec_with_switches();
    let project = built(&contract);
    project.write("contracts/orders/orders.qnt", &spec);
    let mut lines = Vec::new();
    for scene in [None, Some("lost")] {
        lines.push(line_of(&spec, "oneOrder", scene, false, None));
        lines.push(line_of(&spec, "toldOnce", scene, false, None));
    }
    let in_lost = off_line(&spec, "DEDUP", "toldOnce", Some("lost"), false);
    lines.extend([
        // It breaks in the main module, so `lost` has no line of it.
        off_line(&spec, "DEDUP", "oneOrder", None, true),
        off_line(&spec, "DEDUP", "toldOnce", None, false),
        in_lost.clone(),
        off_line(&spec, "NOOP", "oneOrder", None, false),
        off_line(&spec, "NOOP", "toldOnce", None, false),
    ]);
    keep_lines(&project, &lines);
    let model = model_of(&project, "orders");
    assert_eq!(model["switches"][0]["is"], "guards");
    assert_eq!(model["switches"][0]["breaks"][0]["module"], "now");
    assert_eq!(model["properties"][0]["switches"][0]["is"], "guards");
    let not_tried = |project: &Project| -> Vec<String> {
        let drawn = project.drawn("orders");
        let all = drawn.attention.iter().map(|one| one.says.clone());
        all.filter(|says| says.contains("was not tried")).collect()
    };
    assert_eq!(not_tried(&project), [] as [&str; 0]);

    lines.retain(|line| *line != in_lost);
    keep_lines(&project, &lines);
    assert_eq!(
        not_tried(&project),
        ["orders.qnt was not tried for told-once."],
        "nothing tells what DEDUP is to it in lost"
    );
}

/// A switch that no property breaks without is told of each property
/// that an operation with the switch has to do with, and of no other.
#[test]
fn a_switch_that_guards_nothing_is_told_of_the_properties_its_operations_are_of() {
    let spec = spec_with_switches();
    let project = built(&said());
    project.write("contracts/orders/orders.qnt", &spec);
    let mut lines = vec![
        line_of(&spec, "oneOrder", None, false, None),
        line_of(&spec, "toldOnce", None, false, None),
    ];
    for switch in ["DEDUP", "NOOP"] {
        lines.push(off_line(&spec, switch, "oneOrder", None, false));
        lines.push(off_line(&spec, switch, "toldOnce", None, false));
    }
    keep_lines(&project, &lines);
    let model = model_of(&project, "orders");
    assert_eq!(
        model["switches"],
        json!([{ "name": "DEDUP", "is": "idle", "breaks": [] },
               { "name": "NOOP", "is": "idle", "breaks": [] }])
    );
    for property in model["properties"].as_array().unwrap() {
        assert_eq!(
            property["switches"],
            json!([{ "name": "DEDUP", "is": "idle", "breaks": [] }]),
            "NOOP is of no operation: {}",
            property["operations"]
        );
    }
}

/// A property that holds where no switch was turned off yet, as one
/// tried by a Cox before, or since a switch came to the model, is told
/// as not tried; a switch that everything breaks with is not decided,
/// and no warning.
#[test]
fn a_switch_that_was_not_turned_off_is_told_as_not_tried() {
    let spec = spec_with_switches();
    let project = built(&said());
    project.write("contracts/orders/orders.qnt", &spec);
    let on = [
        line_of(&spec, "oneOrder", None, false, None),
        line_of(&spec, "toldOnce", None, true, None),
    ];
    keep_lines(&project, &on);
    let model = model_of(&project, "orders");
    let is = |model: &Value| -> Vec<String> {
        let all = model["switches"].as_array().unwrap().iter();
        all.map(|one| {
            format!(
                "{} {}",
                one["name"].as_str().unwrap(),
                one["is"].as_str().unwrap()
            )
        })
        .collect()
    };
    assert_eq!(is(&model), ["DEDUP not_run", "NOOP not_run"]);
    assert_eq!(model["properties"][0]["switches"][0]["is"], "not_run");
    let drawn = project.drawn("orders");
    let mut all = drawn.attention.iter();
    assert!(
        all.any(|one| one.says == "orders.qnt was not tried for one-order."),
        "{:?}",
        of_model(&drawn)
    );

    // Tried with it off for a specification that is another now.
    let mut lines = on.to_vec();
    lines.push(off_line(
        "module now { }\n",
        "DEDUP",
        "oneOrder",
        None,
        true,
    ));
    lines.push(off_line(&spec, "NOOP", "oneOrder", None, false));
    keep_lines(&project, &lines);
    assert_eq!(
        is(&model_of(&project, "orders")),
        ["DEDUP not_run", "NOOP idle"]
    );

    let broken = [
        line_of(&spec, "oneOrder", None, true, None),
        line_of(&spec, "toldOnce", None, true, None),
    ];
    keep_lines(&project, &broken);
    let model = model_of(&project, "orders");
    assert_eq!(is(&model), ["DEDUP undecided", "NOOP undecided"]);
    assert_eq!(model["properties"][0]["switches"][0]["is"], "undecided");
    let drawn = project.drawn("orders");
    let mut all = drawn.attention.iter();
    assert!(
        !all.any(|one| one.says.contains("off.") || one.says.contains("was not tried")),
        "{:?}",
        of_model(&drawn)
    );
}

/// A model with no switch tells none.
#[test]
fn a_model_with_no_switch_tells_none() {
    let model = model_of(&built(&said()), "orders");
    assert_eq!(model.get("switches"), None);
    assert_eq!(model["properties"][0].get("switches"), None);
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
    assert!(super::super::fresh::written_by_cox(
        &project.0,
        "contracts/orders/model/itf/now.oneOrder.itf.json"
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

/// The specification of [`SPEC`] in three files: its own, one of its
/// folder, and one that other contracts import too.
const OWN: &str = "\
module orders {
  import types.* from \"./lib/types\"
  import retry(WITHIN = 30).* from \"../shared/retry\"
  var orders: Set[Order]
  var view: View
  action init = all { orders' = Set(), view' = Waiting }
  action receive = all {
    not(isGivenAgain(0, 99)),
    orders' = orders.union(Set({ id: orders.size(), intent: 1 })),
    view' = Told,
  }
  action step = receive
  // What is to hold
  val oneOrder = Set(1).forall(i => orders.filter(o => o.intent == i).size() <= 1)
  val toldOnce = view == Told implies orders.size() >= 1
}
";
const TYPES: &str = "\
module types {
  type View = Waiting | Told
  type Order = { id: int, intent: int }
}
";
const RETRY: &str = "\
// What every contract that sends again says of it.
module retry {
  const WITHIN: int
  // Whether an answer is given again
  pure def isGivenAgain(at: int, now: int): bool = at >= now - WITHIN
}
";

fn of_several() -> Project {
    let mut contract = said();
    contract["model"]["main"] = json!("orders");
    let project = built(&contract);
    project.write("contracts/orders/orders.qnt", OWN);
    project.write("contracts/orders/lib/types.qnt", TYPES);
    project.write("contracts/shared/retry.qnt", RETRY);
    project
}

fn problems_of(project: &Project) -> Vec<String> {
    let model = model_of(project, "orders");
    assert_eq!(model["files"], json!([]), "no file is told");
    let problems = model["problems"].as_array().unwrap().iter();
    problems
        .map(|one| one.as_str().unwrap().to_owned())
        .collect()
}

#[test]
fn a_specification_is_told_with_the_files_it_imports() {
    let project = of_several();
    let model = model_of(&project, "orders");
    assert_eq!(model["problems"], json!([]));
    let names: Vec<&str> = (model["files"].as_array().unwrap().iter())
        .map(|file| file["name"].as_str().unwrap())
        .collect();
    assert_eq!(
        names,
        ["orders.qnt", "lib/types.qnt", "../shared/retry.qnt"]
    );

    let at = |pair: &Value, link: usize| {
        let token = &pair["links"][link]["quint"][0];
        (
            token["file"].as_u64().unwrap(),
            text_at(&model, "quint", token),
        )
    };
    let orders = &model["pairs"][0];
    assert_eq!(at(orders, 0), (1, "id: int"));
    assert_eq!(at(orders, 1), (1, "intent: int"));
    let judge = &model["pairs"][1];
    assert_eq!(judge["group"], "rule");
    assert_eq!(at(judge, 0), (2, "at >= now - WITHIN"));
    assert_eq!(at(&model["assumptions"][1], 0), (0, "var view: View"));
    // The module that is run gives the constant of another file its value.
    assert_eq!(model["assumptions"][0]["value"], "30");
    // `oneOrder` names `orders`, whose type is of another file.
    assert_eq!(model["properties"][0]["at"]["file"], 0);
    assert_eq!(orders["affects"][0]["property"], "one-order");
}

#[test]
fn what_quint_found_counts_until_a_file_it_imports_changes() {
    let project = of_several();
    let files = |retry: &str| {
        [
            ("orders.qnt", OWN),
            ("lib/types.qnt", TYPES),
            ("../shared/retry.qnt", retry),
        ]
        .map(|(name, text)| (name.to_owned(), text.to_owned()))
    };
    let ran = |val: &str, breaks| ValRan {
        ending: None,
        distinct_states: None,
        checker: None,
        val: val.to_owned(),
        scene: None,
        off: None,
        of: ValRan::sum(&files(RETRY), "orders"),
        breaks,
        tried: Tried { runs: 10, steps: 5 },
        steps: Vec::new(),
        itf: None,
        seeks: ValSeeks::Break,
        reached: false,
    };
    let file = vals_of(&project.0.join("contracts/orders"));
    std::fs::create_dir_all(file.parent().unwrap()).unwrap();
    let all = [ran("oneOrder", true), ran("toldOnce", false)];
    std::fs::write(file, vals_written(&all)).unwrap();
    let found = |project: &Project| {
        let model = model_of(project, "orders");
        [0, 1].map(|nth| model["properties"][nth]["found"]["is"].clone())
    };
    assert_eq!(found(&project), ["breaks", "holds"]);

    let before = project.tag("orders");
    let other = RETRY.replace("at >= now", "at > now");
    project.write("contracts/shared/retry.qnt", &other);
    assert_ne!(project.tag("orders"), before, "the page is told again");
    assert_eq!(found(&project), ["stale", "stale"]);
    let contract = project.drawn("orders");
    let stale = contract
        .attention
        .iter()
        .filter(|one| one.kind == Needs::Stale);
    assert!(stale.count() > 0, "{:?}", contract.attention);
}

/// Two files may import one, which is told once.
#[test]
fn a_file_that_two_import_is_no_circle() {
    let project = of_several();
    let again = "{\n  import retry(WITHIN = 1) as again from \"../../shared/retry\"\n";
    let types = TYPES.replacen("{\n", again, 1);
    project.write("contracts/orders/lib/types.qnt", &types);
    let model = model_of(&project, "orders");
    assert_eq!(model["problems"], json!([]));
    assert_eq!(model["files"].as_array().unwrap().len(), 3);
}

/// A page that was told what is wrong asks again, and is told anew.
#[test]
fn an_import_that_is_put_right_is_told_again() {
    let project = of_several();
    let retry = project.0.join("contracts/shared/retry.qnt");
    std::fs::remove_file(&retry).unwrap();
    let before = project.tag("orders");
    assert_eq!(problems_of(&project).len(), 1);
    project.write("contracts/shared/retry.qnt", RETRY);
    assert_ne!(project.tag("orders"), before);
    assert_eq!(model_of(&project, "orders")["problems"], json!([]));
}

#[test]
fn a_model_of_too_many_files_is_refused() {
    let project = of_several();
    for nth in 0..64 {
        let next = nth + 1;
        let text = format!("module m{nth} {{\n  import m{next}.* from \"./m{next}\"\n}}\n");
        project.write(&format!("contracts/orders/m{nth}.qnt"), &text);
    }
    let many = OWN.replace("\"./lib/types\"", "\"./m0\"");
    project.write("contracts/orders/orders.qnt", &many);
    assert_eq!(
        problems_of(&project),
        ["the model is of more than 64 files: m63.qnt is not read"]
    );
}

#[test]
fn files_that_import_each_other_in_a_circle_are_refused() {
    let project = of_several();
    let circle = TYPES.replace(
        "module types {",
        "module types {\n  import orders.* from \"../orders\"",
    );
    project.write("contracts/orders/lib/types.qnt", &circle);
    assert_eq!(
        problems_of(&project),
        [
            "the files of the model import each other in a circle: orders.qnt → lib/types.qnt → orders.qnt"
        ]
    );
    let itself = OWN.replace("\"./lib/types\"", "\"../orders/orders\"");
    project.write("contracts/orders/orders.qnt", &itself);
    assert_eq!(
        problems_of(&project),
        ["the files of the model import each other in a circle: orders.qnt → orders.qnt"]
    );
}

#[test]
fn an_import_is_read_only_as_a_file_of_the_project() {
    let outside = Project::with(&[("retry.qnt", RETRY), ("deep/retry.qnt", RETRY)]);

    // By its path, whether the file is there or not.
    for path in ["../../../retry", "../../../nothing/there"] {
        let project = of_several();
        let leaves = OWN.replace("../shared/retry", path);
        project.write("contracts/orders/orders.qnt", &leaves);
        assert_eq!(
            problems_of(&project),
            [format!(
                "\"{path}\" leads out of the project, so it is not read (orders.qnt imports it)"
            )]
        );
    }
    let project = of_several();
    let there = outside.0.join("retry").display().to_string();
    let leaves = OWN.replace("../shared/retry", &there);
    project.write("contracts/orders/orders.qnt", &leaves);
    assert_eq!(
        problems_of(&project),
        [format!(
            "\"{there}\" leads out of the project, so it is not read (orders.qnt imports it)"
        )]
    );
    let project = of_several();
    project.write(
        "contracts/orders/orders.qnt",
        &OWN.replace("../shared/retry", "lib/.."),
    );
    assert_eq!(
        problems_of(&project),
        ["\"lib/..\" is no file (orders.qnt imports it)"]
    );

    // A link to a file of the project is read.
    let project = of_several();
    let retry = project.0.join("contracts/shared/retry.qnt");
    std::fs::rename(&retry, project.0.join("retry.qnt")).unwrap();
    std::os::unix::fs::symlink(project.0.join("retry.qnt"), &retry).unwrap();
    assert_eq!(model_of(&project, "orders")["problems"], json!([]));

    // By a link, of the file and of a folder above it.
    let told = "../shared/retry.qnt leads out of the project, so it is not read (orders.qnt \
                imports it)";
    let project = of_several();
    let retry = project.0.join("contracts/shared/retry.qnt");
    std::fs::remove_file(&retry).unwrap();
    std::os::unix::fs::symlink(outside.0.join("retry.qnt"), &retry).unwrap();
    assert_eq!(problems_of(&project), [told]);
    let project = of_several();
    let shared = project.0.join("contracts/shared");
    std::fs::remove_dir_all(&shared).unwrap();
    std::os::unix::fs::symlink(outside.0.join("deep"), &shared).unwrap();
    assert_eq!(problems_of(&project), [told]);
}

#[test]
fn an_import_that_is_not_there_is_told_with_the_file_that_has_it() {
    let project = of_several();
    std::fs::remove_file(project.0.join("contracts/shared/retry.qnt")).unwrap();
    assert_eq!(
        problems_of(&project),
        ["../shared/retry.qnt is not there (orders.qnt imports it)"]
    );
    // Quint adds `.qnt` to what is written, so a path with it names none.
    let project = of_several();
    let with = OWN.replace("\"./lib/types\"", "\"./lib/types.qnt\"");
    project.write("contracts/orders/orders.qnt", &with);
    assert_eq!(
        problems_of(&project),
        ["lib/types.qnt.qnt is not there (orders.qnt imports it)"]
    );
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
            "orders.qnt has no `Order.none`, for orders",
            "the contract's pattern has no scenario `none`, for orders"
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
    let documented = include_str!("../../../../../../docs/configuration.md");
    let (_, section) = documented
        .split_once("### The Quint model of a contract\n")
        .unwrap();
    let (_, example) = section.split_once("```json\n").unwrap();
    let (example, _) = example.split_once("```").unwrap();
    let models = [(example.to_owned(), 1), (example_of(FORMAT), 2)];
    for (model, pairs) in models {
        let contract = format!(
            r#"{{ "title": "Orders", "invariants": [{{ "id": "no-duplicate-order", "says": "One" }}], {model} }}"#
        );
        let project = Project::with(&[("contracts/orders/contract.json", &contract)]);
        let told = project.drawn("orders").model.unwrap();
        assert_eq!((told.pairs.len(), told.observed.len()), (pairs, 1));
    }
}

/// The examples of a model's structure read, and name nothing that is
/// not there.
#[test]
fn what_is_documented_of_the_structure_of_a_model_reads() {
    let documented = include_str!("../../../../../../docs/configuration.md");
    let (_, section) = documented
        .split_once("#### The structure of a model\n")
        .unwrap();
    let example = |after: &str| {
        let (_, example) = after.split_once("```json\n\"model\": {\n").unwrap();
        let (example, _) = example.split_once("```").unwrap();
        format!(r#"{{ "file": "m.qnt", "main": "M", {example}"#)
            .replace("\"file\": \"print_slip.qnt\",", "")
    };
    let whole: crate::contracts::contract::ModelSaid =
        serde_json::from_str(&example(section)).unwrap();
    assert_eq!(whole.problems(&BTreeSet::new()), Vec::<String>::new());
    assert_eq!(
        (whole.actors.len(), whole.boundaries[0].faults.len()),
        (3, 2)
    );
    let (_, common) = section.split_once("##### A structure in common\n").unwrap();
    let common: crate::contracts::contract::ModelSaid =
        serde_json::from_str(&example(common)).unwrap();
    assert_eq!(common.shared, ["../shared/oes_printers.json"]);
    assert_eq!(common.problems(&BTreeSet::new()), Vec::<String>::new());
}

/// `"model": {…}` as `format` gives it as an example.
fn example_of(format: &str) -> String {
    let (_, model) = format.split_once("\n\"model\": {").unwrap();
    let (model, _) = model.split_once("\n}\n").unwrap();
    format!("\"model\": {{{model}\n}}")
}

/// The code that the format's example of a model names, each file with
/// its text.
const OF_EXAMPLE: [(&str, &str); 5] = [
    (
        "src/orders/schema.sql",
        "CREATE TABLE orders (id INTEGER);\n",
    ),
    (
        "src/orders/types.ts",
        "export interface Order {\n  lines: readonly Line[];\n}\n",
    ),
    (
        "src/orders/service.ts",
        "export async function place(intent: Intent, order: Order) {\n  if (await \
         recentOrder(intent)) {\n    return;\n  }\n  order.at = Date.now();\n  await \
         insertOrder(order);\n}\n",
    ),
    ("src/orders/retry.ts", "await insertOrder(again);\n"),
    ("src/orders/import.ts", "rows.forEach(insertOrder);\n"),
];

/// The project that the form of a contract of properties gives as its
/// example: the contract with `model` in full, the model's file, and the
/// code and the Map that they name.
fn of_example() -> Project {
    let contract = (MODEL_FORMAT.split("\n\n"))
        .find(|part| part.starts_with('{'))
        .unwrap();
    let model: Value = serde_json::from_str(&format!("{{{}}}", example_of(MODEL_FORMAT))).unwrap();
    let contract = edited(contract, |contract| {
        assert_eq!(
            contract["model"]["properties"],
            model["model"]["properties"]
        );
        contract["model"] = model["model"].clone();
    });
    let (_, spec) = MODEL_FORMAT.split_once("// place_order.qnt\n").unwrap();
    let (spec, _) = spec.split_once("\n\n").unwrap();
    let shop = Shop::new();
    // The example names the state of the orders `orders`.
    let inspected = inspected_with(|_, _| {}).replace("orders::accepted", "orders");
    shop.answers("inspect.json", &inspected);
    let project = Project(shop.into_folder());
    for (file, text) in OF_EXAMPLE {
        project.write(file, text);
    }
    project.write("contracts/place-order/contract.json", &contract);
    project.write("contracts/place-order/place_order.qnt", spec);
    project
}

/// An agent that writes a contract as the format's example is written is
/// refused nothing.
#[test]
fn the_format_s_example_of_a_model_names_nothing_that_is_not_there() {
    let project = of_example();
    let model = project.drawn("place-order").model.unwrap();

    assert_eq!(model.unpaired(), Unpaired::default());
    let model = serde_json::to_value(&model).unwrap();
    let names = |all: &Value| -> Vec<String> {
        let all = all.as_array().unwrap().iter();
        all.map(|one| one["name"].as_str().unwrap().to_owned())
            .collect()
    };
    assert_eq!(names(&model["objects"]), ["Order"]);
    let links = &model["pairs"][1]["links"];
    assert_eq!(links[0]["code"][0]["until"], 4, "{links}");
    let unguarded = &links[2];
    assert_eq!(unguarded["role"], "unguarded");
    assert_eq!(unguarded["quint"], json!([]));
    assert_eq!(unguarded["code"].as_array().unwrap().len(), 1);
}

/// The example says the model's structure as the format has it written:
/// one module run by TLC with no scene beside it, a person with no
/// module, and a boundary with the ground of each of its three axes.
#[test]
fn the_format_s_example_of_a_structure_is_written_as_the_format_says() {
    let project = of_example();
    assert_eq!(model_of(&project, "place-order")["problems"], json!([]));
    let said: crate::contracts::contract::ModelSaid = serde_json::from_str(&format!(
        "{{{}",
        example_of(MODEL_FORMAT).split_once('{').unwrap().1
    ))
    .unwrap();
    let invariants = BTreeSet::from(["no-duplicate-order"]);
    assert_eq!(said.problems(&invariants), Vec::<String>::new());
    let said = serde_json::to_value(&said).unwrap();
    assert_eq!(
        (&said["checker"], &said["scenes"], &said["main"]),
        (&json!("tlc"), &Value::Null, &json!("place_order_now"))
    );
    let roles: Vec<&Value> = (said["actors"].as_array().unwrap().iter())
        .map(|actor| &actor["role"])
        .collect();
    assert_eq!(roles, ["system", "outside", "person"]);
    let person = said["actors"][2].as_object().unwrap();
    assert!(!person.contains_key("module") && !person.contains_key("states"));
    let boundary = &said["boundaries"][0];
    for axis in ["direction", "sync", "irreversible"] {
        assert!(boundary["evidence"][axis]["refs"][0].is_string(), "{axis}");
    }
    for legacy in ["protocol", "correlation"] {
        assert!(boundary.get(legacy).is_none(), "{legacy}");
    }
    let fault = &boundary["faults"][0];
    assert_eq!(
        (&fault["status"], &fault["actions"]),
        (&json!("active"), &json!(["place"]))
    );
    assert_eq!(said["actions"]["place"]["boundary"], boundary["id"]);
    // The switch is turned off by Cox, in no module of the example.
    let (_, spec) = MODEL_FORMAT.split_once("// place_order.qnt\n").unwrap();
    let (spec, _) = spec.split_once("\n\n").unwrap();
    assert!(spec.contains("DEDUP = true") && !spec.contains("DEDUP = false"));
    assert!(
        spec.contains("clock < MOST,\n      DEDUP implies"),
        "a bound that is no guard's"
    );
}

/// What the example is refused for once it is written the ways the
/// format says not to.
#[test]
fn the_format_s_example_is_refused_as_the_format_says() {
    let spec = |edit: &dyn Fn(&mut Value)| {
        let project = of_example();
        let file = "contracts/place-order/contract.json";
        let text = std::fs::read_to_string(project.0.join(file)).unwrap();
        project.write(
            file,
            &edited(&text, |contract| edit(&mut contract["model"])),
        );
        let unpaired = project.drawn("place-order").model.unwrap().unpaired();
        assert_eq!((unpaired.code, unpaired.map), (Vec::new(), Vec::new()));
        unpaired.spec
    };
    // An object is a type of records, and not the variable that keeps them.
    assert_eq!(
        spec(&|model| model["outside"][0]["object"] = json!("orders")),
        ["place_order.qnt has no object `orders`, for import"]
    );
    // `in` is a definition or a module, and not a field or a file.
    assert_eq!(
        spec(&|model| model["contrasts"][0]["guard"]["in"] = json!("Order.at")),
        [
            "`o.at > clock - 30` is not in `Order.at` of place_order.qnt, for contrasts of \
          no-duplicate-order"
        ]
    );
    assert_eq!(
        spec(&|model| model["contrasts"][0]["guard"]["in"] = json!("place_order")),
        [] as [&str; 0]
    );
    // A text that the model has twice is told apart by its definition.
    assert_eq!(
        spec(&|model| model["pairs"][1]["links"][1]["quint"] = json!(["orders"])),
        [
            "`orders` is in place_order.qnt 8 times, for place: name the definition it is in, or \
             more of its line"
        ]
    );
}

/// A contract of properties is told of `model` and of the evidence what
/// any contract is, and nothing of a table of states or of a pattern.
#[test]
fn the_form_of_a_contract_of_properties_has_all_of_the_model_and_no_table_or_pattern() {
    let of_model = |format: &'static str| {
        let (_, model) = format.split_once("// place_order.qnt\n").unwrap();
        let (model, _) = model.split_once("\n\n`check_contract`, or").unwrap();
        model
    };
    assert_eq!(of_model(MODEL_FORMAT), of_model(FORMAT));
    for left_out in ["\"views\":", "\"pattern\":"] {
        assert!(FORMAT.contains(left_out), "{left_out}");
        assert!(!MODEL_FORMAT.contains(left_out), "{left_out}");
    }
    let (_, evidence) = FORMAT
        .split_once("Evidence, `contracts/<name>/evidence.json`")
        .unwrap();
    assert!(MODEL_FORMAT.contains(evidence), "the evidence");
    for told in [
        "`result`",
        "`failed`",
        "`already_failing`",
        "`diff`",
        "`baseline_failed`",
    ] {
        assert!(MODEL_FORMAT.contains(told), "{told}");
    }
}

/// A specification with a `temporal` among its properties, and a
/// boundary between two modules.
const WAITS: &str = "\
module waits {
  var sent: bool
  var seen: bool
  action init = all { sent' = false, seen' = false }
  action send = all { not(sent), sent' = true, seen' = seen }
  action onTimeout = all { sent, not(seen), sent' = sent, seen' = true }
  action step = any { send, onTimeout }
  val sentFirst = seen implies sent
  temporal lands = eventually(seen)
}
";

fn waiting() -> Value {
    json!({
        "title": "Waits",
        "invariants": [{ "id": "first", "says": "Seen after sent" },
                       { "id": "lands", "says": "It is seen at last" }],
        "model": {
            "file": "waits.qnt", "main": "waits",
            "properties": { "first": "sentFirst", "lands": "lands" },
            "actors": [
                { "id": "staff", "name": "Staff", "role": "person", "note": "Fingers and eyes" },
                { "id": "ours", "name": "Ours", "role": "system", "module": "waits", "map": "orders",
                  "states": ["sent"] },
                { "id": "device", "name": "Device", "role": "outside",
                  "observes": [{ "name": "What it shows", "var": "seen" }] },
            ],
            "boundaries": [
                { "id": "wire", "from": "ours", "to": "device", "direction": "both", "sync": "async",
                  "irreversible": true, "protocol": "A request, and its answer",
                  "faults": [{ "id": "#1", "name": "No answer", "status": "active",
                               "handled_by": ["onTimeout"] },
                             { "id": "#2", "name": "Twice", "status": "off" }] },
            ],
            "actions": { "send": { "from": "ours", "to": "device", "role": "system", "label": "Sends" },
                         "onTimeout": { "role": "system" } },
        },
    })
}

fn waits(contract: &Value) -> Project {
    Project::with(&[
        ("contracts/waits/contract.json", &contract.to_string()),
        ("contracts/waits/waits.qnt", WAITS),
    ])
}

#[test]
fn a_temporal_property_and_how_its_run_ends_are_told_with_the_actors_and_boundaries() {
    let said = waiting();
    let project = waits(&said);
    let steps = json!([
        { "action": "init", "changes": { "seen": "false", "sent": "false" },
          "state": { "seen": "false", "sent": "false" } },
    ]);
    let ran = |val: &str, breaks: bool| ValRan {
        val: val.to_owned(),
        scene: None,
        off: None,
        of: ValRan::sum(&[("waits.qnt".to_owned(), WAITS.to_owned())], "waits"),
        breaks,
        tried: Tried::EVERY_STATE,
        steps: if breaks {
            serde_json::from_value(steps.clone()).unwrap()
        } else {
            Vec::new()
        },
        itf: None,
        seeks: ValSeeks::Break,
        reached: false,
        ending: breaks.then_some(crate::contracts::contract::ModelEnding::Stuttering),
        distinct_states: Some(5403),
        checker: Some(crate::contracts::contract::ModelChecker::Tlc),
    };
    let file = vals_of(&project.0.join("contracts/waits"));
    std::fs::create_dir_all(file.parent().unwrap()).unwrap();
    std::fs::write(
        file,
        vals_written(&[ran("sentFirst", false), ran("lands", true)]),
    )
    .unwrap();

    let model = model_of(&project, "waits");
    assert_eq!(model["problems"], json!([]));
    assert_eq!(model["checker"], "tlc");
    let (first, lands) = (&model["properties"][0], &model["properties"][1]);
    assert_eq!(first.get("kind"), None, "of every state, as before");
    assert_eq!(lands["kind"], "liveness");
    assert_eq!(
        first["found"],
        json!({ "is": "holds", "tried": "all 5403 distinct states", "distinct_states": 5403,
                "checker": "tlc" })
    );
    assert_eq!(
        lands["found"],
        json!({ "is": "breaks", "tried": "all 5403 distinct states", "steps": steps,
                "ending": "stuttering", "distinct_states": 5403, "checker": "tlc" })
    );
    // As the contract says them.
    assert_eq!(model["actors"], said["model"]["actors"]);
    assert_eq!(model["boundaries"], said["model"]["boundaries"]);
    assert_eq!(model["lanes"], said["model"]["actions"]);
    // An operation is of the actor whose module it is written in.
    let actions = model["actions"].as_array().unwrap();
    assert!(actions.iter().all(|action| action["module"] == "waits"));
}

#[test]
fn a_model_that_says_none_of_it_is_told_as_before() {
    let model = model_of(&built(&said()), "orders");
    for key in ["checker", "actors", "boundaries", "lanes"] {
        assert_eq!(model.get(key), None, "{key}");
    }
    let properties = model["properties"].as_array().unwrap();
    assert!(properties.iter().all(|one| one.get("kind").is_none()));
    let found = properties[0]["found"].as_object().unwrap();
    for key in ["ending", "distinct_states", "checker"] {
        assert!(!found.contains_key(key), "{key}");
    }
    let actions = model["actions"].as_array().unwrap();
    assert!(actions.iter().all(|action| action.get("module").is_none()));
}

#[test]
fn what_the_structure_names_that_is_not_there_is_a_problem() {
    let mut said = waiting();
    said["model"]["checker"] = json!("sim");
    said["model"]["actors"][1]["module"] = json!("theirs");
    said["model"]["boundaries"][0]["faults"][0]["handled_by"] =
        json!(["waits::onTimeout", "retry"]);
    said["model"]["actions"]["resend"] = json!({});
    let model = model_of(&waits(&said), "waits");
    assert_eq!(
        model["problems"],
        json!([
            "waits.qnt has no module `theirs`, which model.actors says ours is",
            "waits.qnt has no action `retry`, which the fault #1 of the boundary wire is handled by",
            "waits.qnt has no action `resend`, which model.actions names",
            "model.checker is `sim`, and lands is the `temporal` `lands`, which the simulator cannot \
             break: leave `checker` out, or say `tlc`",
        ])
    );
    assert_eq!(model.get("checker"), None);

    // What is wrong with the contract by itself refuses it.
    let mut said = waiting();
    said["model"]["boundaries"][0]["from"] = json!("staff");
    said["model"]["boundaries"][0]["to"] = json!("nobody");
    said["model"]["actions"]["send"]["to"] = json!("nobody");
    let Told::Invalid { problems, .. } = waits(&said).told("waits") else {
        panic!("it reads");
    };
    assert_eq!(
        problems,
        [
            "model.boundaries[0] (wire): from is `staff`, a person: a boundary is between systems \
             and devices, and a person is fingers and eyes",
            "model.boundaries[0] (wire): to is `nobody`, which is none of model.actors",
            "model.actions.send: to is `nobody`, which is none of model.actors",
        ]
    );
}

#[test]
fn how_an_action_goes_on_is_told_in_its_order() {
    let mut said = waiting();
    let then = json!([
        { "to": "staff", "label": "Shows it" },
        { "to": "device", "label": "Is pressed", "reply": true },
        { "to": "ours", "label": "Never hears", "lost": true, "boundary": "wire" },
    ]);
    said["model"]["actions"]["send"]["then"] = then.clone();
    let model = model_of(&waits(&said), "waits");
    assert_eq!(model["problems"], json!([]));
    assert_eq!(model["lanes"]["send"]["then"], then);
    assert_eq!(model["lanes"]["onTimeout"].get("then"), None);
    said["model"]["actions"]["send"]["then"] = json!([]);
    let model = model_of(&waits(&said), "waits");
    assert_eq!(model["lanes"]["send"].get("then"), None);
}

#[test]
fn a_leg_that_goes_from_nowhere_or_to_nothing_is_a_problem() {
    let problems = |action: &Value| {
        let mut said = waiting();
        said["model"]["actions"]["send"] = action.clone();
        let Told::Invalid { problems, .. } = waits(&said).told("waits") else {
            panic!("it reads: {action}");
        };
        problems
    };
    assert_eq!(
        problems(&json!({ "from": "ours", "to": "device", "then": [
            { "to": "device", "label": "Stays" },
            { "to": "nobody", "label": "Goes" },
            { "to": "staff", "label": "Shows it", "boundary": "air" },
            { "to": "staff", "label": "Stays" },
        ] })),
        [
            "model.actions.send.then[0]: to is `device`, where it starts: name the actor it goes \
             on to",
            "model.actions.send.then[1]: to is `nobody`, which is none of model.actors",
            "model.actions.send.then[2]: boundary is `air`, which is none of model.boundaries",
            "model.actions.send.then[3]: to is `staff`, where it starts: name the actor it goes \
             on to",
        ]
    );
    assert_eq!(
        problems(&json!({ "from": "ours", "then": [{ "to": "staff", "label": "Shows it" }] })),
        ["model.actions.send.then: it goes on from `to`, which is not said: name it"]
    );
    for leg in [
        json!({ "to": "staff" }),
        json!({ "to": "staff", "label": "Shows it", "from": "device" }),
    ] {
        let told = problems(&json!({ "to": "device", "then": [leg] }));
        assert_eq!(told.len(), 1, "{told:?}");
    }
}

/// Code that a line is sent from and, over a channel, taken in.
const LINE: &str = "\
export function deliver(line: string) {
  channel.push(line);
}
export function take(line: string) {
  kept.add(line);
}
";

/// The contract of [`waiting`], whose action `send` enters `code`, with
/// what `src/line.ts` is.
fn entering(code: &Value, line: &str) -> Project {
    let mut said = waiting();
    said["model"]["actions"]["send"]["code"] = code.clone();
    let project = waits(&said);
    project.write("src/line.ts", line);
    project
}

#[test]
fn the_code_an_action_enters_is_told_where_it_is_now_in_the_order_it_runs() {
    let code = json!([
        { "code": "src/line.ts", "has": "export function take(line: string) {" },
        { "code": "src/line.ts", "has": "export function deliver(line: string) {" },
    ]);
    let lines = |line: &str| -> Vec<Value> {
        let model = model_of(&entering(&code, line), "waits");
        assert_eq!(model["problems"], json!([]));
        assert_eq!(model["sources"][0]["path"], "src/line.ts");
        let code = model["lanes"]["send"]["code"].as_array().unwrap();
        code.iter().map(|token| token["line"].clone()).collect()
    };
    assert_eq!(lines(LINE), [4, 1]);
    assert_eq!(lines(&format!("// Lines.\n\n{LINE}")), [6, 3]);
}

#[test]
fn an_action_that_enters_no_code_is_told_so_apart_from_one_it_is_not_said_of() {
    let model = model_of(&entering(&json!([]), LINE), "waits");
    assert_eq!(model["lanes"]["send"]["code"], json!([]));
    let model = model_of(&waits(&waiting()), "waits");
    assert_eq!(model["lanes"]["send"].get("code"), None);
}

#[test]
fn an_action_that_enters_code_that_is_not_there_once_is_unpaired() {
    let unpaired = |has: &str| {
        let code = json!([{ "code": "src/line.ts", "has": has }]);
        let project = entering(&code, LINE);
        project.drawn("waits").model.unwrap().unpaired().code
    };
    assert_eq!(unpaired("export function take(line: string) {"), [""; 0]);
    assert_eq!(
        unpaired("function drop("),
        ["`function drop(` is not in src/line.ts any more, for send"]
    );
    let gone = json!([{ "code": "src/line.ts", "has": "function drop(" }]);
    let model = model_of(&entering(&gone, LINE), "waits");
    assert_eq!(model["lanes"]["send"].get("code"), None);
    assert_eq!(
        unpaired("line: string"),
        [
            "`line: string` is in src/line.ts 2 times, for send: say its lines, as \
          `src/line.ts:22-26`"
        ]
    );
    let code = json!([{ "code": "src/line.ts" }]);
    let Told::Invalid { problems, .. } = entering(&code, LINE).told("waits") else {
        panic!("it reads");
    };
    assert_eq!(
        problems,
        [
            "model.actions.send: code: say a text of `src/line.ts` in `has`, or lines, as \
          `src/line.ts:22-26`"
        ]
    );
}

const PARTS: &str = include_str!("../fixtures/parts/contract.json");
const PARTS_SHARED: &str = include_str!("../fixtures/parts/oes_printers.json");
const PARTS_SPEC: &str = include_str!("../fixtures/parts/print_slip.qnt");
const PARTS_WIRE: &str = include_str!("../fixtures/parts/oes_printers_boundary.qnt");

/// A contract of a model in two files, whose printer and whose boundary
/// to it are said in a file that other contracts have too.
fn parts(contract: &Value, shared: &Value) -> Project {
    Project::with(&[
        ("contracts/print-slip/contract.json", &contract.to_string()),
        ("contracts/print-slip/print_slip.qnt", PARTS_SPEC),
        ("contracts/print-slip/oes_printers_boundary.qnt", PARTS_WIRE),
        ("contracts/shared/oes_printers.json", &shared.to_string()),
    ])
}

fn parts_said() -> (Value, Value) {
    let said = serde_json::from_str(PARTS).unwrap();
    (said, serde_json::from_str(PARTS_SHARED).unwrap())
}

#[test]
fn a_contract_is_told_anew_as_the_code_an_action_of_a_file_it_shares_enters_changes() {
    let (said, mut shared) = parts_said();
    shared["actions"]["sendOk"]["code"] =
        json!([{ "code": "src/line.ts", "has": "export function take(line: string) {" }]);
    let project = parts(&said, &shared);
    project.write("src/line.ts", LINE);
    let line = || model_of(&project, "print-slip")["lanes"]["sendOk"]["code"][0]["line"].clone();
    let before = project.tag("print-slip");
    assert_eq!(line(), 4);
    project.write("src/line.ts", &format!("\n{LINE}"));
    assert_ne!(project.tag("print-slip"), before);
    assert_eq!(line(), 5);
}

#[test]
fn a_model_has_the_actors_boundaries_and_actions_of_the_files_it_shares() {
    let (mut said, shared) = parts_said();
    let project = parts(&said, &shared);
    let model = model_of(&project, "print-slip");
    assert_eq!(model["problems"], json!([]));
    let ids = |list: &Value| -> Vec<String> {
        let all = list.as_array().unwrap().iter();
        all.map(|one| one["id"].as_str().unwrap().to_owned())
            .collect()
    };
    // Its own first, then those of the file.
    assert_eq!(ids(&model["actors"]), ["staff", "oes", "printer"]);
    assert_eq!(ids(&model["boundaries"]), ["oes-printers"]);
    assert_eq!(model["lanes"]["sendOk"], shared["actions"]["sendOk"]);
    assert_eq!(
        model["lanes"]["restart"],
        said["model"]["actions"]["restart"]
    );
    // A folder of files in common is no contract.
    let listed: Vec<String> = (project.listing().contracts.iter())
        .map(|one| one.name.clone())
        .collect();
    assert_eq!(listed, ["print-slip"]);

    // What the contract says itself of one stands in place of the file's.
    said["model"]["actors"]
        .as_array_mut()
        .unwrap()
        .push(json!({ "id": "printer", "name": "Kitchen printer", "role": "outside" }));
    said["model"]["actions"]["sendOk"] = json!({ "label": "Done" });
    let before = project.tag("print-slip");
    project.write("contracts/print-slip/contract.json", &said.to_string());
    let model = model_of(&project, "print-slip");
    assert_eq!(model["actors"][2]["name"], "Kitchen printer");
    assert_eq!(model["lanes"]["sendOk"], json!({ "label": "Done" }));
    assert_eq!(model["lanes"]["sendErr"], shared["actions"]["sendErr"]);

    // The page is told again once the file changes.
    let before_shared = project.tag("print-slip");
    assert_ne!(before_shared, before);
    let mut other = shared.clone();
    other["boundaries"][0]["irreversible"] = json!(false);
    project.write("contracts/shared/oes_printers.json", &other.to_string());
    assert_ne!(project.tag("print-slip"), before_shared);
    assert_eq!(
        model_of(&project, "print-slip")["boundaries"][0].get("irreversible"),
        None
    );
}

#[test]
fn a_file_in_common_that_does_not_read_and_what_it_leaves_unsaid_are_problems() {
    let (mut said, shared) = parts_said();
    said["model"]["shared"] = json!(["../shared/gone.json", "../../../outside.json"]);
    let project = parts(&said, &shared);
    project.write("contracts/shared/broken.json", "{ \"actors\": 1 }");
    let problems = |project: &Project| -> Vec<String> {
        let problems = model_of(project, "print-slip")["problems"].clone();
        serde_json::from_value(problems).unwrap()
    };
    let told = problems(&project);
    assert_eq!(told[0], "../shared/gone.json is not there");
    assert!(told[1].starts_with("../../../outside.json "), "{}", told[1]);
    // With no file, the boundary's ends and the printer are nowhere.
    assert!(
        told.contains(
            &"model.actions.sendRequest: to is `printer`, which is none of model.actors".to_owned()
        ),
        "{told:?}"
    );
    said["model"]["shared"] = json!(["../shared/broken.json"]);
    project.write("contracts/print-slip/contract.json", &said.to_string());
    assert!(
        problems(&project)[0].starts_with("../shared/broken.json does not read: "),
        "{:?}",
        problems(&project)
    );

    // What names no file of JSON refuses the contract.
    said["model"]["shared"] = json!(["/etc/hosts.json", "../shared/printers.yaml"]);
    project.write("contracts/print-slip/contract.json", &said.to_string());
    assert_eq!(
        project.problems("print-slip"),
        [
            "model.shared[0] is `/etc/hosts.json`: name a `.json` file by its path from the \
             contract's folder",
            "model.shared[1] is `../shared/printers.yaml`: name a `.json` file by its path from the \
             contract's folder",
        ]
    );
}

#[test]
fn a_state_is_said_by_its_name_alone_or_with_what_a_page_says_of_it() {
    let (said, shared) = parts_said();
    let model = model_of(&parts(&said, &shared), "print-slip");
    // As the contract says them, either way.
    let oes = &model["actors"][1];
    assert_eq!(oes["states"], said["model"]["actors"][1]["states"]);
    assert_eq!(oes["states"][3], "OesSlip::restarts");
    assert_eq!(oes["faults"], said["model"]["actors"][1]["faults"]);
    assert_eq!(model["boundaries"][0], shared["boundaries"][0]);
    let card = |var: &str| {
        let mut cards = model["state_cards"].as_array().unwrap().iter();
        cards.find(|card| card["var"] == var).unwrap().clone()
    };
    assert_eq!(
        card("OesSlip::watching"),
        json!({
            "part": "oes", "var": "OesSlip::watching", "name": "watching", "module": "OesSlip",
            "type": "Set[SlipId]", "kind": "set", "role": "volatile",
            "says": "The slips watched while an answer is awaited (lost on a restart)",
            "mutations": [
                { "op": "startPrint", "tag": "add" },
                { "op": "onOk", "tag": "remove" },
                { "op": "onErr", "tag": "remove" },
                { "op": "onTimeout", "tag": "remove" },
                { "op": "restart", "tag": "clear", "fault": "Stop and restart while working" },
                { "op": "recover", "tag": "add" },
                { "op": "restartAndRequeue", "tag": "clear", "fault": "Stop and restart while working" },
            ],
        })
    );
    let kinds: Vec<(String, String)> = (model["state_cards"].as_array().unwrap().iter())
        .map(|card| {
            let text = |key: &str| card[key].as_str().unwrap().to_owned();
            (text("var"), text("kind"))
        })
        .collect();
    let kinds: Vec<(&str, &str)> = (kinds.iter())
        .map(|(var, kind)| (var.as_str(), kind.as_str()))
        .collect();
    assert_eq!(
        kinds,
        [
            ("OesSlip::slips", "fsm"),
            ("OesSlip::nextId", "counter"),
            ("OesSlip::watching", "set"),
            ("OesSlip::restarts", "counter"),
            ("PrinterDevice::jobs", "fsm"),
            ("PrinterDevice::paper", "counter"),
            // Its records have one of several, which no action takes
            // from one to another: it is no machine.
            ("AsyncBoundary::outbound", "set"),
            ("AsyncBoundary::inbound", "set"),
        ]
    );
    assert_eq!(card("PrinterDevice::paper")["role"], "observed");
    assert_eq!(
        card("AsyncBoundary::inbound")["mutations"][2],
        json!({ "op": "dropInbound", "tag": "remove", "fault": "Lost (outbound / inbound)" })
    );
}

#[test]
fn a_variable_that_keeps_one_of_several_states_is_the_machine_its_actions_make() {
    let (said, shared) = parts_said();
    let model = model_of(&parts(&said, &shared), "print-slip");
    let cards = model["state_cards"].as_array().unwrap();
    let fsm = |var: &str| cards.iter().find(|card| card["var"] == var).unwrap()["fsm"].clone();
    let edges = |fsm: &Value| -> Vec<String> {
        let edges = fsm["edges"].as_array().unwrap().iter();
        let said = edges.map(|edge| {
            let from = edge["from"].as_str().unwrap_or("·");
            let fault = edge.get("fault").map_or("", |_| " !");
            format!(
                "{from} -> {} by {}{fault}",
                edge["to"].as_str().unwrap(),
                edge["op"].as_str().unwrap()
            )
        });
        said.collect()
    };
    let slips = fsm("OesSlip::slips");
    assert_eq!(
        (&slips["of"], &slips["field"]),
        (&json!("SlipState"), &json!("state"))
    );
    // In the order they are declared.
    assert_eq!(
        slips["nodes"],
        json!(["Queued", "Printing", "Printed", "Failed", "Unknown"])
    );
    assert_eq!(slips["terminal"], json!(["Printed", "Failed", "Unknown"]));
    assert_eq!(
        edges(&slips),
        [
            // One that makes a record leaves no state.
            "· -> Queued by issue",
            "Queued -> Printing by startPrint",
            "Printing -> Printed by onOk",
            // Each branch of an `if` is a state it may come to.
            "Queued -> Queued by failQueued",
            "Queued -> Failed by failQueued",
            "Printing -> Queued by onErr",
            "Printing -> Failed by onErr",
            "Printing -> Unknown by onTimeout",
            // What an `if` asks for inside the new value, with no guard.
            "Printing -> Queued by restartAndRequeue !",
        ]
    );
    let jobs = fsm("PrinterDevice::jobs");
    assert_eq!(
        jobs["nodes"],
        json!(["JobPending", "JobEmitted", "JobClosed"])
    );
    assert_eq!(jobs["terminal"], json!(["JobClosed"]));
    assert_eq!(
        edges(&jobs),
        [
            "· -> JobPending by accept",
            "JobPending -> JobEmitted by emitPaper",
            "JobEmitted -> JobClosed by completeWithOk",
            "JobPending -> JobClosed by rejectWithErr",
        ]
    );
    // The comment above the action.
    assert_eq!(
        jobs["edges"][1]["says"],
        "Puts it on paper (irreversible, counted up to 2)"
    );
}

#[test]
fn an_action_of_the_module_that_is_run_is_told_with_the_actions_of_its_parts_it_calls() {
    let (said, shared) = parts_said();
    let model = model_of(&parts(&said, &shared), "print-slip");
    let calls = &model["action_calls"];
    // By the module's own name, whatever the import calls it, and
    // without those that leave everything as it is.
    assert_eq!(
        calls["sendRequest"],
        json!(["OesSlip::startPrint", "AsyncBoundary::send"])
    );
    assert_eq!(calls["dupOutbound"], json!(["PrinterDevice::accept"]));
    assert_eq!(calls["restart"], json!(["OesSlip::restart"]));
    // An action that only chooses among others calls none itself.
    assert_eq!(calls.get("step"), None);
    assert_eq!(calls.get("oesProgress"), None);
    // A scene is told where it is not as the main module.
    assert_eq!(
        model["scene_calls"],
        json!({ "SlipRequeueOnRestart": { "restart": ["OesSlip::restartAndRequeue"] } })
    );
}

#[test]
fn a_property_is_told_with_the_actors_and_boundaries_it_reads() {
    let (said, shared) = parts_said();
    let model = model_of(&parts(&said, &shared), "print-slip");
    let reads = |id: &str| {
        let mut properties = model["properties"].as_array().unwrap().iter();
        properties.find(|one| one["id"] == id).unwrap()["reads_parts"].clone()
    };
    // The boundary between two actors it reads, and no one whose eyes
    // it does not speak of.
    assert_eq!(
        reads("no-double-print"),
        json!(["oes", "printer", "oes-printers"])
    );
    // What the staff see is a `val` it comes to through `accounted`.
    assert_eq!(
        reads("every-slip-lands"),
        json!(["staff", "oes", "printer", "oes-printers"])
    );
    // A model that says no actor is told none of it.
    let plain = model_of(&built(&self::said()), "orders");
    for key in ["state_cards", "action_calls", "scene_calls"] {
        assert_eq!(plain.get(key), None, "{key}");
    }
    assert!(
        plain["properties"]
            .as_array()
            .unwrap()
            .iter()
            .all(|one| one.get("reads_parts").is_none())
    );
}

#[test]
fn a_state_that_is_no_variable_of_the_model_is_a_problem() {
    let (mut said, shared) = parts_said();
    said["model"]["actors"][1]["states"][3] = json!({ "var": "OesSlip::alerted" });
    said["model"]["actors"][1]["states"][1] = json!("OesSlip::nowhere");
    let model = model_of(&parts(&said, &shared), "print-slip");
    assert_eq!(
        model["problems"],
        json!([
            "print_slip.qnt has no variable `OesSlip::nowhere`, which the model says is a state of oes",
            "print_slip.qnt has no variable `OesSlip::alerted`, which the model says is a state of oes",
        ])
    );
}

/// What is promised, said of what is seen from outside alone.
const PROMISE: &str = "\
module Promise {
  // No more slips than orders pressed.
  pure def noExtraSlip(slipsOnPaper: int, pressedOrders: int): bool =
    slipsOnPaper <= pressedOrders
  // The kitchen knows of every order taken.
  pure def knownOrTold(accepted: int, printed: int): bool =
    accepted <= printed
}

module Paper {
  // One paper for one request.
  pure def onePaper(printed: int): bool = within(printed, 1)
  pure def within(n: int, most: int): bool = n <= most
}
";

/// The parts, and the module that joins them and says the promises of
/// them: one by a name of its own, one by the promise's name, and one of
/// a whole run.
const LAYERS: &str = "\
module Impl {
  var orders: int
  action init = orders' = 0
  action unchanged = orders' = orders
  action place = orders' = orders + 1
  // The table is full.
  action refuse = all { orders >= 2, orders' = orders }
  val listed = orders
}

module Printer {
  var paper: int
  action init = paper' = 0
  action unchanged = paper' = paper
  action print = paper' = paper + 1
  def printedCount(n: int): int = if (n > 0) paper else 0
}

module Verify {
  import Promise.* from \"./promise\"
  import Paper from \"./promise\"
  import Impl as Oes
  import Printer

  var intents: int
  def pressed(k: int): int = intents * k
  val slipsOnPaper = Printer::printedCount(1)
  action init = all { intents' = 0, Oes::init, Printer::init }
  action printSideUnchanged = all { Printer::unchanged }
  action answerWith(n: int): bool = all { intents' = intents + n, Printer::print }
  action oesPlace = all { Oes::place, answerWith(1) }
  action oesRefuse = all { Oes::refuse, intents' = intents, printSideUnchanged }
  action idle = all { Oes::unchanged, intents' = intents, printSideUnchanged }
  // What the system does by itself.
  action oesProgress = any { oesPlace, oesRefuse }
  action step = any { oesPlace, oesRefuse, idle }
  val vars = (intents, Oes::orders, Printer::paper)
  val noExtraSlipHolds = noExtraSlip(slipsOnPaper, pressed(1))
  val onePaper = Paper::onePaper(slipsOnPaper)
  val told = knownOrTold(Oes::listed, slipsOnPaper)
  val noExtraEither = and {
    noExtraSlip(slipsOnPaper, pressed(1)),
    noExtraSlip(
      Printer::printedCount(2),
      pressed(2),
    ),
  }
  temporal lands = weakFair(oesProgress, vars) implies always(eventually(told))
}
";

fn layered() -> Value {
    let project = Project::with(&[
        (
            "contracts/layers/contract.json",
            &json!({
                "title": "Layers",
                "invariants": [{ "id": "no-extra", "says": "No slip that was not asked for" },
                               { "id": "one-paper", "says": "One paper for one request" },
                               { "id": "lands", "says": "An order taken is told of" },
                               { "id": "either", "says": "No slip of either printer" }],
                "model": {
                    "file": "layers.qnt", "main": "Verify",
                    "properties": { "no-extra": "noExtraSlipHolds", "one-paper": "onePaper",
                                    "lands": "lands", "either": "noExtraEither" },
                    "actors": [
                        { "id": "oes", "name": "Oes", "role": "system", "module": "Impl",
                          "states": ["Impl::orders"] },
                        { "id": "printer", "name": "Printer", "role": "outside",
                          "module": "Printer", "states": ["Printer::paper"] },
                    ],
                },
            })
            .to_string(),
        ),
        ("contracts/layers/layers.qnt", LAYERS),
        ("contracts/layers/promise.qnt", PROMISE),
    ]);
    let model = model_of(&project, "layers");
    assert_eq!(model["problems"], json!([]));
    model
}

/// The terms of the property `id` of `model`, each by its role and name.
fn terms_of(model: &Value, id: &str) -> Vec<(String, String)> {
    let mut properties = model["properties"].as_array().unwrap().iter();
    let property = properties.find(|one| one["id"] == id).unwrap();
    let terms = property["terms"].as_array().unwrap().iter();
    let told = |key: &str, term: &Value| term[key].as_str().unwrap().to_owned();
    terms
        .map(|term| (told("role", term), told("name", term)))
        .collect()
}

fn roled(terms: &[(&str, &str)]) -> Vec<(String, String)> {
    let owned = |(role, name): &(&str, &str)| ((*role).to_owned(), (*name).to_owned());
    terms.iter().map(owned).collect()
}

#[test]
fn a_property_is_told_what_is_promised_with_what_it_is_said_of() {
    let model = layered();
    // The promise of a module whose names are said as the main module's
    // own, first, then what it is said of, through what that names.
    assert_eq!(
        terms_of(&model, "no-extra"),
        roled(&[
            ("contract", "Promise::noExtraSlip"),
            ("binding", "slipsOnPaper"),
            ("binding", "pressed"),
            ("binding", "Printer::printedCount"),
        ])
    );
    let promise = &model["properties"][0]["terms"][0];
    assert_eq!(
        *promise,
        json!({
            "role": "contract", "name": "Promise::noExtraSlip", "module": "Promise",
            "head": "pure def noExtraSlip(slipsOnPaper: int, pressedOrders: int): bool",
            "body": "slipsOnPaper <= pressedOrders",
            "says": "No more slips than orders pressed.",
            "file": "promise.qnt", "line": 3,
        })
    );
    // A promise is told by its module, though the `val` that says it of
    // the parts has its name, and with the promises it is made of.
    assert_eq!(
        terms_of(&model, "one-paper"),
        roled(&[
            ("contract", "Paper::onePaper"),
            ("contract", "Paper::within"),
            ("binding", "slipsOnPaper"),
            ("binding", "Printer::printedCount"),
        ])
    );
}

#[test]
fn a_property_of_a_whole_run_is_told_what_is_taken_to_go_on_happening() {
    let model = layered();
    // Through the `val` between, with the action that is to go on, and
    // neither the variables that is said over nor what the action
    // chooses among.
    assert_eq!(
        terms_of(&model, "lands"),
        roled(&[
            ("contract", "Promise::knownOrTold"),
            ("binding", "told"),
            ("binding", "Impl::listed"),
            ("binding", "slipsOnPaper"),
            ("binding", "Printer::printedCount"),
            ("fairness", "oesProgress"),
        ])
    );
    let fair = &model["properties"][2]["terms"][5];
    assert_eq!(fair["head"], "action oesProgress");
    assert_eq!(fair["body"], "any { oesPlace, oesRefuse }");
    assert_eq!(fair["says"], "What the system does by itself.");
    // A model that says no part is told none of it.
    let plain = model_of(&built(&self::said()), "orders");
    let mut properties = plain["properties"].as_array().unwrap().iter();
    assert!(properties.all(|one| one.get("terms").is_none()));
}

/// What the promises of the property `id` of `model` are given.
fn bindings_of<'m>(model: &'m Value, id: &str) -> &'m Value {
    let mut properties = model["properties"].as_array().unwrap().iter();
    &properties.find(|one| one["id"] == id).unwrap()["bindings"]
}

#[test]
fn a_promise_is_told_what_it_is_given_for_each_name_it_is_said_of() {
    let model = layered();
    // A promise called by its bare name, with the terms that what it is
    // given names, itself or through what that names.
    assert_eq!(
        *bindings_of(&model, "no-extra"),
        json!([
            { "param": "slipsOnPaper", "of": "Promise::noExtraSlip",
              "args": ["slipsOnPaper"],
              "uses": ["slipsOnPaper", "Printer::printedCount"] },
            { "param": "pressedOrders", "of": "Promise::noExtraSlip",
              "args": ["pressed(1)"], "uses": ["pressed"] },
        ])
    );
    // A promise called by its module, from a `val` of its own name: the
    // promise it calls itself is given nothing.
    assert_eq!(
        *bindings_of(&model, "one-paper"),
        json!([
            { "param": "printed", "of": "Paper::onePaper", "args": ["slipsOnPaper"],
              "uses": ["slipsOnPaper", "Printer::printedCount"] },
        ])
    );
    // A property of a whole run, through the `val` that calls the
    // promise.
    assert_eq!(
        *bindings_of(&model, "lands"),
        json!([
            { "param": "accepted", "of": "Promise::knownOrTold", "args": ["Oes::listed"],
              "uses": ["Impl::listed"] },
            { "param": "printed", "of": "Promise::knownOrTold", "args": ["slipsOnPaper"],
              "uses": ["slipsOnPaper", "Printer::printedCount"] },
        ])
    );
    // A model that says no part is told none of it.
    let plain = model_of(&built(&self::said()), "orders");
    let mut properties = plain["properties"].as_array().unwrap().iter();
    assert!(properties.all(|one| one.get("bindings").is_none()));
}

#[test]
fn a_promise_called_more_than_once_is_told_all_it_is_given() {
    // Each text once, on one line, whatever lines and commas it is
    // written with.
    assert_eq!(
        *bindings_of(&layered(), "either"),
        json!([
            { "param": "slipsOnPaper", "of": "Promise::noExtraSlip",
              "args": ["slipsOnPaper", "Printer::printedCount(2)"],
              "uses": ["slipsOnPaper", "Printer::printedCount"] },
            { "param": "pressedOrders", "of": "Promise::noExtraSlip",
              "args": ["pressed(1)", "pressed(2)"], "uses": ["pressed"] },
        ])
    );
}

#[test]
fn an_action_is_told_what_it_calls_through_the_actions_of_its_own_module() {
    let calls = &layered()["action_calls"];
    assert_eq!(calls["oesPlace"], json!(["Impl::place", "Printer::print"]));
    // One that asks for something and changes nothing is called, and one
    // that only leaves everything as it is is not.
    assert_eq!(calls["oesRefuse"], json!(["Impl::refuse"]));
    assert_eq!(calls.get("idle"), None);
    assert_eq!(calls.get("printSideUnchanged"), None);
    assert_eq!(calls.get("oesProgress"), None);
    assert_eq!(calls.get("step"), None);
}

/// A module of which the module that is run has a copy for each of the
/// names `copies`, each with a constant of its own, beside a copy of
/// another that it calls by another name.
fn copied(copies: &[&str]) -> String {
    let each =
        |line: &dyn Fn(&str) -> String| copies.iter().map(|copy| line(copy)).collect::<String>();
    let others = |but: &str, does: &str| {
        let does = |copy: &str| if copy == but { does } else { "unchanged" };
        each(&|copy| format!("{copy}::{}, ", does(copy)))
    };
    let imports = each(&|copy| format!("  import Wire(NAME = \"{copy}\") as {copy}\n"));
    let inits = each(&|copy| format!("{copy}::init, "));
    let acts = each(&|copy| {
        format!(
            "  action send{copy} = all {{ Oes::place, {} }}\n  \
             action lose{copy} = all {{ Oes::unchanged, {} }}\n  \
             val quiet{copy} = {copy}::inFlight <= 1\n",
            others(copy, "send(1)"),
            others(copy, "dropOutbound"),
        )
    });
    let steps = each(&|copy| format!("send{copy}, lose{copy}, "));
    format!(
        "module Wire {{\n  const NAME: str\n  var outbound: Set[int]\n  \
         action init = outbound' = Set()\n  action unchanged = outbound' = outbound\n  \
         action send(n: int): bool = outbound' = outbound.union(Set(n))\n  \
         // It is lost on the way.\n  \
         action dropOutbound = all {{ outbound.size() > 0, outbound' = Set() }}\n  \
         val inFlight = outbound.size()\n}}\n\n\
         module Impl {{\n  const GUARD: bool\n  var orders: int\n  action init = orders' = 0\n  \
         action unchanged = orders' = orders\n  action place = orders' = orders + 1\n}}\n\n\
         module Verify {{\n  import Impl(GUARD = true) as Oes\n{imports}\n  \
         action init = all {{ Oes::init, {inits} }}\n{acts}  \
         action step = any {{ {steps} }}\n}}\n"
    )
}

/// The model of a contract whose boundaries are the copies `copies`,
/// each by the name the module that is run gives it.
fn of_copies(copies: &[&str]) -> Value {
    let boundary = |copy: &&str| {
        // One says the action that is its fault, and the other leaves
        // it to the action of the run that calls it.
        let actions = if *copy == "WireA" {
            json!(["WireA::dropOutbound"])
        } else {
            json!([])
        };
        json!({ "id": format!("oes-{copy}"), "from": "oes", "to": "device", "direction": "both",
                "sync": "async", "module": copy, "states": ["outbound"],
                "faults": [{ "id": format!("lost-{copy}"), "name": "Lost", "status": "active",
                             "actions": actions }] })
    };
    let quiet = |copy: &&str| (format!("quiet-{copy}"), json!(format!("quiet{copy}")));
    let says = |copy: &&str| json!({ "id": format!("quiet-{copy}"), "says": "Little on the way" });
    let contract = json!({
        "title": "Copies",
        "invariants": copies.iter().map(says).collect::<Vec<_>>(),
        "model": {
            "file": "copies.qnt", "main": "Verify",
            "properties": copies.iter().map(quiet).collect::<serde_json::Map<_, _>>(),
            "actors": [
                { "id": "oes", "name": "Oes", "role": "system", "module": "Oes",
                  "states": ["orders"] },
                { "id": "device", "name": "Device", "role": "outside" },
            ],
            "boundaries": copies.iter().map(boundary).collect::<Vec<_>>(),
            "actions": { "loseWireB": { "role": "fault", "fault": "lost-WireB" } },
        },
    });
    let project = Project::with(&[
        ("contracts/copies/contract.json", &contract.to_string()),
        ("contracts/copies/copies.qnt", &copied(copies)),
    ]);
    model_of(&project, "copies")
}

/// Of `model`, the card of the state of the boundary of the copy `copy`:
/// its variable, its module, and each action that changes it with the
/// fault it is.
fn card_of_copy(model: &Value, copy: &str) -> Value {
    let mut cards = model["state_cards"].as_array().unwrap().iter();
    let card = cards.find(|card| card["part"] == format!("oes-{copy}"));
    let card = card.unwrap_or_else(|| panic!("no card of {copy}: {}", model["state_cards"]));
    let mutations = card["mutations"].as_array().unwrap().iter();
    let faults: Vec<Value> = mutations
        .map(|one| json!([one["op"], one["fault"]]))
        .collect();
    json!([card["var"], card["module"], faults])
}

fn reads_of(model: &Value, id: &str) -> Value {
    let mut properties = model["properties"].as_array().unwrap().iter();
    properties.find(|one| one["id"] == id).unwrap()["reads_parts"].clone()
}

#[test]
fn two_copies_of_a_module_that_the_contract_names_are_two_parts() {
    let model = of_copies(&["WireA", "WireB"]);
    assert_eq!(model["problems"], json!([]));
    assert_eq!(
        card_of_copy(&model, "WireA"),
        json!([
            "WireA::outbound",
            "WireA",
            [["send", null], ["dropOutbound", "lost-WireA"]]
        ])
    );
    assert_eq!(
        card_of_copy(&model, "WireB"),
        json!([
            "WireB::outbound",
            "WireB",
            [["send", null], ["dropOutbound", "lost-WireB"]]
        ])
    );
    // An actor that is a copy with constants of its own, by the name
    // the module that is run gives it.
    let mut cards = model["state_cards"].as_array().unwrap().iter();
    let oes = cards.find(|card| card["part"] == "oes").unwrap();
    assert_eq!(
        (&oes["var"], &oes["module"]),
        (&json!("Oes::orders"), &json!("Oes"))
    );
    let calls = &model["action_calls"];
    assert_eq!(calls["sendWireA"], json!(["Oes::place", "WireA::send"]));
    assert_eq!(calls["sendWireB"], json!(["Oes::place", "WireB::send"]));
    assert_eq!(calls["loseWireA"], json!(["WireA::dropOutbound"]));
    assert_eq!(calls["loseWireB"], json!(["WireB::dropOutbound"]));
    // What a property reads of one copy, through what the copy's own
    // names are made of, is not read of the other.
    assert_eq!(reads_of(&model, "quiet-WireA"), json!(["oes-WireA"]));
    assert_eq!(reads_of(&model, "quiet-WireB"), json!(["oes-WireB"]));
}

#[test]
fn one_copy_of_a_module_that_the_contract_names_is_told_by_its_own_name() {
    let model = of_copies(&["WireB"]);
    assert_eq!(model["problems"], json!([]));
    assert_eq!(
        card_of_copy(&model, "WireB"),
        json!([
            "WireB::outbound",
            "WireB",
            [["send", null], ["dropOutbound", "lost-WireB"]]
        ])
    );
    let calls = &model["action_calls"];
    assert_eq!(calls["sendWireB"], json!(["Oes::place", "WireB::send"]));
    assert_eq!(calls["loseWireB"], json!(["WireB::dropOutbound"]));
    assert_eq!(reads_of(&model, "quiet-WireB"), json!(["oes-WireB"]));
}

/// Each action a module of the contract's own chooses among is told with
/// whether a run takes it, of the main module or else of a scene.
#[test]
fn each_action_is_told_with_whether_a_run_takes_it() {
    let mut contract = said();
    contract["model"]["scenes"] = json!([{ "module": "calm" }]);
    let spec = format!(
        "{SPEC}module calm {{\n  var on: bool\n  action init = on' = true\n  action rest = on' = \
         false\n  action wake = on' = true\n  action nap = on' = on\n  action step = any {{ rest, \
         wake, nap }}\n}}\n"
    );
    let project = built(&contract);
    project.write("contracts/orders/orders.qnt", &spec);
    let takes = |project: &Project| model_of(project, "orders")["takes"].clone();
    let of_calm = |all: &Value| -> Vec<Value> {
        let all = all.as_array().unwrap().iter();
        all.filter(|one| one["module"] == "calm").cloned().collect()
    };
    let unlooked = of_calm(&takes(&project));
    assert_eq!(unlooked.len(), 3);
    assert!(unlooked.iter().all(|one| one["is"] == "not_run"));

    let ran = |action: &str, reached| ValRan {
        seeks: ValSeeks::Take,
        ..line_of(&spec, action, Some("calm"), false, Some(reached))
    };
    keep_lines(&project, &[ran("rest", true), ran("wake", false)]);
    assert_eq!(
        of_calm(&takes(&project)),
        [
            json!({ "action": "rest", "module": "calm", "is": "reached" }),
            json!({ "action": "wake", "module": "calm", "is": "unreached" }),
            json!({ "action": "nap", "module": "calm", "is": "not_run" }),
        ]
    );
}

/// A contract of a repository names a file from there, and the map from
/// the project's folder.
#[test]
fn a_file_of_a_repositorys_contract_is_told_as_the_map_names_it() {
    let project = Project::with(&[
        (
            "directories/shop/contracts/orders/contract.json",
            &said().to_string(),
        ),
        ("directories/shop/contracts/orders/orders.qnt", SPEC),
        ("directories/shop/src/order.ts", CODE),
    ]);
    std::fs::create_dir_all(project.0.join("directories/shop/.git")).unwrap();
    let model = model_of(&project, "shop/orders");
    let source = &model["sources"][0];
    assert_eq!(
        (&source["file"], &source["path"]),
        (
            &json!("src/order.ts"),
            &json!("directories/shop/src/order.ts")
        )
    );
}
