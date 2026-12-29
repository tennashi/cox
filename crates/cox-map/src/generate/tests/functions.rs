//! The functions that are of no type, beside the types of a box.

use super::*;

/// A shop's handlers, functions alone but for what is not a card; its
/// cart, a type and the functions beside it; and the page that calls
/// both.
pub(super) fn shop() -> Index {
    let mut api = File::new(
        "src/api.rs",
        "/// Says what is in the cart.\n\
         pub fn list(cart: &Cart) -> Vec<Item> {\n    \
             fn sort() { reply(); }\n    \
             cart.items();\n    \
             reply();\n    \
             reply();\n\
         }\n\
         fn reply() {}\n\
         impl Display for Foreign {\n    \
             fn fmt(&self) {}\n\
         }\n\
         mod tests {\n    \
             fn lists() { list(); }\n\
         }",
    );
    api.define(&rust("api/list()."), kind::FUNCTION, 1, "list", (0, 6));
    api.define(&rust("api/sort()."), kind::FUNCTION, 2, "sort", (2, 2));
    api.refer(&rust("api/reply()."), 2, "reply");
    api.refer(&rust("cart/impl#[Cart]items()."), 3, "items");
    api.refer(&rust("api/reply()."), 4, "reply");
    api.refer(&rust("api/reply()."), 5, "reply");
    api.define(&rust("api/reply()."), kind::FUNCTION, 7, "reply", (7, 7));
    api.define(
        &rust("api/impl#[Foreign][Display]fmt()."),
        kind::METHOD,
        9,
        "fmt",
        (9, 9),
    );
    api.define(&rust("api/tests/"), kind::MODULE, 11, "tests", (11, 13));
    api.define(
        &rust("api/tests/lists()."),
        kind::FUNCTION,
        12,
        "lists",
        (12, 12),
    );
    api.refer(&rust("api/list()."), 12, "list");

    let mut cart = File::new(
        "src/cart.rs",
        "pub struct Cart {\n    \
             open: bool,\n\
         }\n\
         impl Cart {\n    \
             pub fn items(&self) { price(); }\n\
         }\n\
         fn price() {}\n\
         pub fn empty(cart: &mut Cart) {\n    \
             cart.items();\n\
         }",
    );
    cart.define(&rust("cart/Cart#"), kind::STRUCT, 0, "Cart", (0, 2));
    cart.define(&rust("cart/Cart#open."), kind::FIELD, 1, "open", (1, 1));
    cart.define(
        &rust("cart/impl#[Cart]items()."),
        kind::METHOD,
        4,
        "items",
        (4, 4),
    );
    cart.refer(&rust("cart/price()."), 4, "price");
    cart.define(&rust("cart/price()."), kind::FUNCTION, 6, "price", (6, 6));
    cart.define(&rust("cart/empty()."), kind::FUNCTION, 7, "empty", (7, 9));
    cart.refer(&rust("cart/Cart#"), 7, "Cart");
    cart.refer(&rust("cart/impl#[Cart]items()."), 8, "items");

    let mut page = File::new(
        "src/page.rs",
        "pub struct Page {}\n\
         impl Page {\n    \
             pub fn draw(&self) { list(); }\n\
         }",
    );
    page.define(&rust("page/Page#"), kind::STRUCT, 0, "Page", (0, 0));
    page.define(
        &rust("page/impl#[Page]draw()."),
        kind::METHOD,
        2,
        "draw",
        (2, 2),
    );
    page.refer(&rust("api/list()."), 2, "list");

    index(&[api, cart, page])
}

pub(super) fn shop_boxes() -> Boxes {
    one_level(
        "shop",
        [0, 0, 1000, 220],
        &[
            ("page", &["src/page.rs"], [60, 80]),
            ("api", &["src/api.rs"], [380, 80]),
            ("cart", &["src/cart.rs"], [700, 80]),
        ],
    )
}

/// The cards inside the box `opened`, in id order.
pub(super) fn cards<'m>(map: &'m Generated, opened: &str) -> Vec<&'m str> {
    map.levels[opened]
        .parts
        .keys()
        .map(String::as_str)
        .collect()
}

/// The lines inside the box `opened`, each with whether it is drawn only
/// while an end of it is chosen.
pub(super) fn lines<'m>(map: &'m Generated, opened: &str) -> Vec<(&'m str, &'m str, bool)> {
    let mut lines: Vec<_> = map.levels[opened]
        .lines
        .iter()
        .map(|line| (line.from.as_str(), line.to.as_str(), line.weak))
        .collect();
    lines.sort_unstable();
    lines
}

#[test]
fn a_box_of_functions_alone_opens_on_those_its_modules_hold() {
    let map = generated(&shop_boxes(), &shop());
    // Not the one inside another, nor a test's, nor one of an `impl`.
    assert_eq!(cards(&map, "api"), ["app/api::list", "app/api::reply"]);
    assert_eq!(
        lines(&map, "api"),
        [
            ("app/api::list", "app/api::reply", false),
            ("app/api::list", "cart", false),
            ("page", "app/api::list", false),
        ]
    );
    let node = &map.nodes["app/api::list"];
    assert_eq!(node.kind, NodeKind::Function);
    assert_eq!(node.name, "list");
}

#[test]
fn a_function_of_no_type_tells_what_it_is_what_it_calls_and_where_it_is_used() {
    let map = generated(&shop_boxes(), &shop());
    assert!(!map.types.contains_key("app/api::list"));
    let list = &map.functions["app/api::list"];
    assert_eq!(
        (list.owner.as_str(), list.module.as_str()),
        ("api", "app/api")
    );
    let list = &list.function;
    assert_eq!((list.file.as_str(), list.line), ("src/api.rs", 2));
    assert_eq!(list.doc, "The list.");
    assert_eq!(list.sig, "pub fn list(cart: &Cart) -> Vec<Item> {");
    // What the function inside it calls, it calls.
    let called: Vec<_> = list
        .calls
        .iter()
        .map(|call| (call.key.as_deref(), call.node.as_deref(), call.count))
        .collect();
    assert_eq!(
        called,
        [
            (Some("app/api::reply"), Some("app/api::reply"), 3),
            (Some("app/cart/Cart::items"), Some("app/cart/Cart"), 1),
        ]
    );
    // Each place it is named in, once, by who names it.
    let used =
        |function: &crate::generated::Function| -> Vec<(Option<String>, Option<String>, bool)> {
            let uses = function.uses.iter();
            uses.map(|used| (used.function.clone(), used.node.clone(), used.test))
                .collect()
        };
    assert_eq!(
        used(list),
        [
            (None, Some("api".to_owned()), true),
            (
                Some("app/page/Page::draw".to_owned()),
                Some("app/page/Page".to_owned()),
                false
            ),
        ]
    );
    let by_list = (
        Some("app/api::list".to_owned()),
        Some("app/api::list".to_owned()),
        false,
    );
    let reply = &map.functions["app/api::reply"].function;
    assert_eq!(
        used(reply),
        [by_list.clone(), by_list.clone(), by_list.clone()]
    );
    // And a type's function tells of it as of one of a type.
    let items = &map.types["app/cart/Cart"].functions[0];
    assert_eq!(items.calls[0].key.as_deref(), Some("app/cart::price"));
    assert_eq!(used(items)[0], by_list);
    assert_eq!(items.uses[0].within, "list");
}

#[test]
fn a_box_of_both_shows_its_functions_beside_its_types() {
    let map = generated(&shop_boxes(), &shop());
    assert_eq!(
        cards(&map, "cart"),
        ["app/cart/Cart", "app/cart::empty", "app/cart::price"]
    );
    // All a function of no type names is drawn; what a type's function
    // names, while one of them is chosen.
    assert_eq!(
        lines(&map, "cart"),
        [
            ("api", "app/cart/Cart", false),
            ("app/cart/Cart", "app/cart::price", true),
            ("app/cart::empty", "app/cart/Cart", false),
        ]
    );
}

#[test]
fn a_card_of_a_function_is_told_by_its_id_as_a_type_is() {
    let map = generated(&shop_boxes(), &shop());
    let detail = serde_json::to_value(map.detail("app/api::list")).unwrap();
    assert_eq!(detail["function"]["key"], "app/api::list");
    assert_eq!(detail["function"]["box"], "api");
    assert!(detail.get("type").is_none());
    let outline = serde_json::to_value(map.outline()).unwrap();
    let head = &outline["functions"]["app/api::list"];
    assert_eq!(
        (&head["name"], &head["kind"]),
        (&"list".into(), &"function".into())
    );
    assert_eq!((&head["box"], &head["line"]), (&"api".into(), &2.into()));
    assert!(head.get("sig").is_none());
    assert!(outline["types"].get("app/api::list").is_none());
}

#[test]
fn an_overload_is_one_function_with_the_code_of_the_one_that_has_it() {
    // scip-typescript gives the signatures and the code one symbol.
    let ts = |name: &str| format!("scip-typescript npm shop 1.0.0 src/`price.ts`/{name}().");
    let mut price = File::new(
        "src/price.ts",
        "export function price(of: string): number;\n\
         export function price(of: string, at?: Date): number {\n  \
           return round(of);\n\
         }\n\
         function round(of: string) {}",
    );
    price.define(&ts("price"), kind::FUNCTION, 0, "price", (0, 0));
    price.define(&ts("price"), kind::FUNCTION, 1, "price", (1, 3));
    price.refer(&ts("round"), 2, "round");
    price.define(&ts("round"), kind::FUNCTION, 4, "round", (4, 4));
    let boxes = one_level(
        "shop",
        [0, 0, 400, 220],
        &[("price", &["src/price.ts"], [60, 80])],
    );
    let map = generated(&boxes, &index(&[price]));
    let (price, round) = ("shop/src/price.ts::price", "shop/src/price.ts::round");
    assert_eq!(cards(&map, "price"), [price, round]);
    assert_eq!(lines(&map, "price"), [(price, round, false)]);
    let calls = &map.functions[price].function.calls;
    assert_eq!(calls[0].key.as_deref(), Some(round));
}

#[test]
fn a_type_and_a_function_of_one_name_are_two_cards() {
    let mut both = File::new("src/both.rs", "pub struct Row(u8);\npub fn Row() {}");
    both.define(&rust("both/Row#"), kind::STRUCT, 0, "Row", (0, 0));
    both.define(&rust("both/Row()."), kind::FUNCTION, 1, "Row", (1, 1));
    let boxes = one_level(
        "app",
        [0, 0, 400, 220],
        &[("both", &["src/both.rs"], [60, 80])],
    );
    let map = generated(&boxes, &index(&[both]));
    assert_eq!(cards(&map, "both"), ["app/both/Row", "app/both::Row"]);
    assert_eq!(map.nodes["app/both/Row"].kind, NodeKind::Type);
    assert_eq!(map.nodes["app/both::Row"].kind, NodeKind::Function);
}

/// The app of one box, `all`, which owns every file.
fn whole() -> Boxes {
    one_level("app", [0, 0, 400, 220], &[("all", &["src"], [60, 80])])
}

#[test]
fn a_function_inside_another_leaves_one_of_its_name_its_card() {
    // rust-analyzer gives the two one symbol, the inner one first.
    let mut runs = File::new(
        "src/runs.rs",
        "fn first() {\n    fn run() {}\n}\npub fn run() {\n    work();\n}\nfn work() {}",
    );
    runs.define(&rust("runs/first()."), kind::FUNCTION, 0, "first", (0, 2));
    runs.define(&rust("runs/run()."), kind::FUNCTION, 1, "run", (1, 1));
    runs.define(&rust("runs/run()."), kind::FUNCTION, 3, "run", (3, 5));
    runs.refer(&rust("runs/work()."), 4, "work");
    runs.define(&rust("runs/work()."), kind::FUNCTION, 6, "work", (6, 6));
    let map = generated(&whole(), &index(&[runs]));
    let (first, run, work) = ("app/runs::first", "app/runs::run", "app/runs::work");
    assert_eq!(cards(&map, "all"), [first, run, work]);
    assert_eq!(lines(&map, "all"), [(run, work, false)]);
    assert_eq!(map.functions[run].function.line, 4);
}

#[test]
fn what_is_marked_as_a_test_or_only_declared_has_no_card() {
    let mut rest = File::new(
        "src/rest.rs",
        "#[tokio::test]\n\
         async fn runs() { helper(); }\n\
         #[cfg(test)]\n\
         mod checks {\n    \
             fn shared() {}\n\
         }\n\
         extern \"C\" {\n    \
             fn getpid() -> i32;\n\
         }\n\
         fn helper() {}",
    );
    rest.define(&rust("rest/runs()."), kind::FUNCTION, 1, "runs", (0, 1));
    rest.refer(&rust("rest/helper()."), 1, "helper");
    rest.define(&rust("rest/checks/"), kind::MODULE, 3, "checks", (2, 5));
    rest.define(
        &rust("rest/checks/shared()."),
        kind::FUNCTION,
        4,
        "shared",
        (4, 4),
    );
    rest.define(&rust("rest/getpid()."), kind::FUNCTION, 7, "getpid", (7, 7));
    rest.define(&rust("rest/helper()."), kind::FUNCTION, 9, "helper", (9, 9));
    let map = generated(&whole(), &index(&[rest]));
    assert_eq!(cards(&map, "all"), ["app/rest::helper"]);
    assert!(map.functions["app/rest::helper"].function.uses[0].test);
}

/// A service of TypeScript, whose file `main.ts` hands `list`, of
/// `list.ts`, to its routes as it is loaded, beside `idle`, which nothing
/// names.
fn routed() -> (Boxes, Index) {
    let ts = |path: &str| format!("scip-typescript npm shop 1.0.0 src/{path}");
    let mut main = File::new(
        "src/main.ts",
        "import { list } from \"./list\";\nconst app = make();\napp.get(\"/items\", list);",
    );
    main.refer_as(&ts("`main.ts`/app."), 1, "app", role::DEFINITION);
    main.refer(&ts("`list.ts`/list()."), 0, "list");
    main.refer(&ts("`list.ts`/list()."), 2, "list");
    let mut list = File::new(
        "src/list.ts",
        "export function list() {}\nexport function idle() {}",
    );
    list.define(&ts("`list.ts`/list()."), kind::FUNCTION, 0, "list", (0, 0));
    list.define(&ts("`list.ts`/idle()."), kind::FUNCTION, 1, "idle", (1, 1));
    let mut boxes = one_level(
        "shop",
        [0, 0, 600, 400],
        &[
            ("main", &["src/main.ts"], [0, 0]),
            ("list", &["src/list.ts"], [300, 0]),
        ],
    );
    driven_by(&mut boxes, "guest", 0, "main");
    (boxes, index(&[main, list]))
}

#[test]
fn a_function_a_module_hands_on_as_it_is_loaded_is_used_there() {
    let (boxes, index) = routed();
    let map = generated(&boxes, &index);
    let list = "shop/src/list.ts::list";
    let uses = &map.functions[list].function.uses;
    let told: Vec<_> = uses
        .iter()
        .map(|used| (used.within.as_str(), used.line, used.node.as_deref()))
        .collect();
    assert_eq!(told, [("main.ts", 3, Some("main"))]);
    assert_eq!(lines(&map, "list"), [("main", list, false)]);
    // Whoever starts the file starts it, and not what is beside it.
    let guest = slice(&map, "guest");
    assert_eq!(shown_in(guest, "list"), [list]);
    assert_eq!((guest.types, guest.functions), (0, 1));
}

#[test]
fn a_function_another_driver_starts_at_ends_a_slice() {
    let mut boxes = shop_boxes();
    driven_by(&mut boxes, "buyer", 80, "page");
    driven_by(&mut boxes, "clerk", 160, "api");
    let map = generated(&boxes, &shop());
    let buyer = slice(&map, "buyer");
    assert_eq!(shown_in(buyer, "api"), ["app/api::list"]);
    assert_eq!(buyer.ends, ["app/api::list"]);
    assert_eq!(buyer.own, ["app/page/Page"]);
}

#[test]
fn a_library_of_functions_alone_opens_on_them_under_each_box_that_holds_it() {
    let mut boxes = linked_boxes(true);
    let mut text = File::new("src/lib/text.rs", "pub fn wrap() {}");
    text.define(&rust("lib/text/wrap()."), kind::FUNCTION, 0, "wrap", (0, 0));
    boxes.nodes.insert("lib".to_owned(), part(&["src/lib"]));
    let map = generated(&boxes, &index(&[text]));
    let under = &map.shared["lib"];
    assert_eq!(under.keys().collect::<Vec<_>>(), ["daemon", "window"]);
    for level in under.values() {
        assert_eq!(level.parts.keys().collect::<Vec<_>>(), ["app/text::wrap"]);
    }
}

#[test]
fn a_function_keeps_its_card_beside_what_the_index_gives_no_lines_of() {
    // scip-typescript tells the method of a parameter's type where it is
    // named alone, so what it spans is a guess, past the function's end.
    let ts = |name: &str| format!("scip-typescript npm shop 1.0.0 src/`setup.ts`/{name}");
    let mut setup = File::new(
        "src/setup.ts",
        "export function setup(deps: { now(): number }) {\n  listen();\n}\n\nfunction listen() {}",
    );
    setup.define(&ts("setup()."), kind::FUNCTION, 0, "setup", (0, 2));
    let now = ts("typeLiteral0:now().");
    setup.refer_as(&now, 0, "now", role::DEFINITION);
    setup.refer(&ts("listen()."), 1, "listen");
    setup.define(&ts("listen()."), kind::FUNCTION, 4, "listen", (4, 4));
    let map = generated(&whole(), &index(&[setup]));
    let (setup, listen) = ("shop/src/setup.ts::setup", "shop/src/setup.ts::listen");
    assert_eq!(cards(&map, "all"), [listen, setup]);
    assert_eq!(lines(&map, "all"), [(setup, listen, false)]);
}

/// A module of the functions `start`, `step` and `help`: the box `run` has
/// them, and `main` has the code that uses `start`.
fn stepped() -> (Boxes, Index) {
    let ts = |path: &str| format!("scip-typescript npm shop 1.0.0 src/{path}");
    let run = |name: &str| ts(&format!("`run.ts`/{name}()."));
    let mut main = File::new("src/main.ts", "import { start } from \"./run\";\nstart();");
    main.refer(&run("start"), 1, "start");
    let mut file = File::new(
        "src/run.ts",
        "export function start() { step(); }\nfunction step() { start(); help(); }\nfunction help() {}",
    );
    file.define(&run("start"), kind::FUNCTION, 0, "start", (0, 0));
    file.refer(&run("step"), 0, "step");
    file.define(&run("step"), kind::FUNCTION, 1, "step", (1, 1));
    file.refer(&run("start"), 1, "start");
    file.refer(&run("help"), 1, "help");
    file.define(&run("help"), kind::FUNCTION, 2, "help", (2, 2));
    let mut test = File::new("src/run.test.ts", "help();");
    test.refer(&run("help"), 0, "help");
    let boxes = one_level(
        "shop",
        [0, 0, 600, 400],
        &[
            ("main", &["src/main.ts", "src/run.test.ts"], [0, 0]),
            ("run", &["src/run.ts"], [300, 0]),
        ],
    );
    (boxes, index(&[main, file, test]))
}

#[test]
fn two_functions_that_call_each_other_have_one_line_both_ways() {
    let (boxes, index) = stepped();
    let map = generated(&boxes, &index);
    let [start, step, help] =
        ["start", "step", "help"].map(|name| format!("shop/src/run.ts::{name}"));
    let ways: Vec<_> = line_ways(&map, "run")
        .into_iter()
        .filter(|(from, to, _)| ![*from, *to].contains(&"main"))
        .collect();
    assert_eq!(
        ways,
        [
            (start.as_str(), step.as_str(), true),
            (step.as_str(), help.as_str(), false)
        ]
    );
}

#[test]
fn a_level_tells_which_functions_the_code_outside_its_box_uses_tests_aside() {
    let (boxes, index) = stepped();
    let map = generated(&boxes, &index);
    assert_eq!(map.levels["run"].entered, ["shop/src/run.ts::start"]);
}
