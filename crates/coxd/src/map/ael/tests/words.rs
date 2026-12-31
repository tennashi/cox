//! What the modules of a contract's specification are called: by the Map's
//! words where the repository has `.cox/`, and by any name where it says
//! its contracts by the schemas of its own `.ael/`.

use serde_json::{Value, json};

use super::{Shop, packaged_with};
use crate::contracts::check::cli::Program;
use crate::contracts::contract::{self, Told};
use crate::contracts::named::Project;

/// The shop's specification in modules of its own, called `handy`, `shop`
/// and `wire`.
fn specified(handy: &str, shop: &str, wire: &str) -> String {
    format!(
        "module {handy} {{
  var wished: int
  action init = wished' = 0
  action wish = all {{ wished < 2, wished' = wished + 1 }}
  action unchanged = wished' = wished
}}
module {shop} {{
  var accepted: int
  action init = accepted' = 0
  action take = accepted' = accepted + 1
  action unchanged = accepted' = accepted
}}
module {wire} {{
  var sent: int
  action init = sent' = 0
  action send = sent' = sent + 1
  action unchanged = sent' = sent
}}
module VerifyOrder {{
  import {handy}
  import {shop}
  import {wire}
  var printed: int
  action init = all {{ {handy}::init, {shop}::init, {wire}::init, printed' = 0 }}
  action handySends = all {{ {handy}::wish, {wire}::send, {shop}::unchanged, printed' = printed }}
  action shopAccepts = all {{
    {shop}::accepted < {handy}::wished,
    {shop}::take, {handy}::unchanged, {wire}::unchanged, printed' = printed,
  }}
  action printerPrints = all {{
    printed < {shop}::accepted, printed' = printed + 1,
    {handy}::unchanged, {shop}::unchanged, {wire}::unchanged,
  }}
  action step = any {{ handySends, shopAccepts, printerPrints }}
  val noDuplicateOrderHolds = {shop}::accepted <= {handy}::wished
  val slipPrintedOnceHolds = printed <= {shop}::accepted
  val orderAccepted = {shop}::accepted > 0
  val slipPrinted = printed > 0
}}
"
    )
}

/// Whether the shop's contract is drawn, with the modules of its parts,
/// and what is wrong with how its modules are called.
fn told(shop: &Shop) -> (Value, Vec<String>) {
    let told = contract::told(shop.root(), "shop/order", None);
    let Told::Drawn { contract, .. } = &told else {
        panic!("{told:?}");
    };
    let drawn = serde_json::to_value(contract).unwrap();
    let modules = ["actors", "boundaries"].map(|parts| {
        let parts = drawn["model"][parts].as_array().unwrap().iter();
        parts.map(|part| part["module"].clone()).collect::<Value>()
    });
    let (_, unpaired) = contract::unpaired(shop.root(), "shop/order").unwrap();
    let of_modules = unpaired.spec.into_iter();
    let of_modules = of_modules.filter(|problem| problem.starts_with("the module "));
    (json!(modules), of_modules.collect())
}

/// The shop with its specification called so, and the roles of `modules`
/// said to be these.
fn shop([handy, shop, wire]: [&str; 3], modules: &[(&str, &str)]) -> Shop {
    shop_of(&specified(handy, shop, wire), modules)
}

fn shop_of(specification: &str, modules: &[(&str, &str)]) -> Shop {
    let shop = Shop::packaged();
    shop.specify("specs/quint/order/verify.qnt", specification);
    let collected = packaged_with(|inserted| {
        for parts in ["c4_roles", "boundaries"] {
            for part in inserted[parts].as_array_mut().unwrap() {
                let id = part["target"]["id"].as_str().unwrap().to_owned();
                if let Some((_, module)) = modules.iter().find(|(of, _)| *of == id) {
                    part["quint_module"] = json!(module);
                }
            }
        }
    });
    shop.answers("collected.json", &collected);
    shop
}

#[test]
fn a_module_called_by_the_map_is_the_part_of_that_name_with_nothing_said() {
    let shop = shop(["Handy", "Shop", "HandyApi"], &[]);
    let (modules, problems) = told(&shop);
    assert_eq!(
        modules,
        json!([["Handy", "Shop", null], ["HandyApi", null]])
    );
    assert_eq!(problems, Vec::<String>::new());
    // A run of the model tells its parts the same.
    let project = Project::of(shop.root());
    let of_model = contract::of_model(&project, "order", Some("shop")).unwrap();
    assert_eq!(of_model.said.actors[0].module.as_deref(), Some("Handy"));
}

#[test]
fn a_module_may_go_by_a_component_inside_its_actor() {
    let shop = shop(["Handy", "Orders", "HandyApi"], &[("shop", "Orders")]);
    let (modules, problems) = told(&shop);
    assert_eq!(modules[0], json!(["Handy", "Orders", null]));
    assert_eq!(problems, Vec::<String>::new());
}

#[test]
fn a_module_said_to_be_a_part_under_a_name_the_map_has_not_is_refused_and_drawn() {
    let shop = shop(
        ["HandyDevice", "Shop", "HandyWire"],
        &[("handy", "HandyDevice"), ("handy_api", "HandyWire")],
    );
    let (modules, problems) = told(&shop);
    assert_eq!(
        modules,
        json!([["HandyDevice", "Shop", null], ["HandyWire", null]])
    );
    assert_eq!(
        problems,
        [
            "the module `HandyDevice` is said to be the component `handy`, and the Map has no \
             such name: call it `Handy`",
            "the module `HandyWire` is said to be the interface `handy_api`, and the Map has no \
             such name: call it `HandyApi`",
        ]
    );
}

#[test]
fn a_module_that_goes_by_another_actor_s_component_is_refused() {
    let shop = shop(["Orders", "Shop", "HandyApi"], &[("handy", "Orders")]);
    let (_, problems) = told(&shop);
    assert_eq!(problems.len(), 1, "{problems:#?}");
    assert!(
        problems[0].starts_with("the module `Orders` is said to be"),
        "{problems:?}"
    );
}

#[test]
fn a_module_that_keeps_a_state_and_is_no_part_is_refused() {
    let shop = shop(["Handy", "Shop", "Wire"], &[]);
    let (_, problems) = told(&shop);
    assert_eq!(
        problems,
        [
            "the module `Wire` keeps a state, and is none of the contract's actors and \
             boundaries: call it by the id of the one it is, as `Printers`, `HandyApi`, \
             `PrinterPoll`"
        ]
    );
}

#[test]
fn a_copy_goes_by_the_name_it_is_imported_by() {
    let copied = specified("Handy", "Shop", "Wire")
        .replace("import Wire", "import Wire as HandyApi")
        .replace("Wire::", "HandyApi::");
    let (modules, problems) = told(&shop_of(&copied, &[]));
    assert_eq!(modules[1], json!(["HandyApi", null]));
    assert_eq!(problems, Vec::<String>::new());
}

#[test]
fn a_copy_that_is_told_by_its_module_s_own_name_is_not_refused() {
    let short = specified("Handy", "Shop", "HandyApi")
        .replace("import Shop", "import Shop as S")
        .replace("Shop::", "S::");
    let (modules, problems) = told(&shop_of(&short, &[]));
    assert_eq!(modules[0], json!(["Handy", "Shop", null]));
    assert_eq!(problems, Vec::<String>::new());
}

#[test]
fn a_component_inside_an_actor_may_keep_its_state_in_a_module_of_its_own() {
    let apart = specified("Handy", "Shop", "HandyApi").replace(
        "module VerifyOrder {",
        "module Orders {\n  var kept: int\n}\nmodule VerifyOrder {\n  import Orders",
    );
    let (modules, problems) = told(&shop_of(&apart, &[]));
    assert_eq!(modules[0], json!(["Handy", "Shop", null]));
    assert_eq!(problems, Vec::<String>::new());
}

#[test]
fn a_module_of_no_state_is_not_taken_for_the_part_of_its_name() {
    let typed = specified("Handy", "Shop", "HandyApi").replace(
        "module VerifyOrder {",
        "module Printers {\n  type Slip = int\n}\nmodule VerifyOrder {\n  import Printers",
    );
    let (modules, problems) = told(&shop_of(&typed, &[]));
    assert_eq!(modules[0], json!(["Handy", "Shop", null]));
    assert_eq!(problems, Vec::<String>::new());
}

#[test]
fn a_check_is_refused_for_a_name_the_map_has_not() {
    let shop = shop(["Handy", "ShopImpl", "HandyApi"], &[("shop", "ShopImpl")]);
    let asked = ["shop/order", "--model"].map(str::to_owned);
    let ran = Program::COX_CHECK.ran(shop.root(), &asked);
    assert_eq!(ran.status, 2);
    assert!(
        ran.err.contains(
            "the module `ShopImpl` is said to be the component `shop`, and the Map has no such \
             name: call it `Shop`, or by the id of a component inside `shop`"
        ),
        "{}",
        ran.err
    );
}

#[test]
fn a_repository_of_its_own_schemas_calls_its_modules_by_any_name() {
    let shop = Shop::new();
    let names = specified("HandyDevice", "OrderImpl", "HandyWire");
    shop.specify("specs/quint/order/verify.qnt", &names);
    let (modules, problems) = told(&shop);
    assert_eq!(modules[0], json!(["HandyDevice", "VerifyOrder", null]));
    assert_eq!(problems, Vec::<String>::new());
}
