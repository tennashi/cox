//! `show_map`, on maps drawn from the index rust-analyzer wrote of a
//! small crate `shop` (see `cox_map::scip`), as coxd would tell them.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use cox_map::Named;
use cox_map::boxes::{self, Boxes};
use cox_map::generate::generate;
use cox_map::generated::found::{Drift, DriftKind, Grain, GrainKind, Responsibility, Site};
use cox_map::generated::{
    Allowed, FreeFunction, Level, Node, NodeKind, Outer, Place, Side, Top, Type, Use, Write, Writer,
};
use cox_map::scip::Index;
use prost::Message as _;
use serde_json::json;
use tokio::sync::mpsc::{UnboundedReceiver, unbounded_channel};

use super::*;
use crate::map::ael::tests::library::Kitted;

/// The index rust-analyzer wrote of `src/lib.rs` of the crate `shop`, and
/// that file.
const FIXTURE: &[u8] = include_bytes!("../../../../../../cox-map/src/scip/fixtures/cart-rust.scip");
const LIB: &str = include_str!("../../../../../../cox-map/src/scip/fixtures/cart-rust.txt");

const ROOT: &str = "/work/shop";

/// A line of a map from `from` to `to`, as a specification tells it.
fn line(from: &str, to: &str) -> Line {
    Line {
        from: from.to_owned(),
        to: to.to_owned(),
        both: false,
        mutual: false,
        weak: false,
        effect: None,
        by: cox_map::generated::By::Hand,
    }
}

/// The shop's map, as its specification tells it, before the code is
/// read: a buyer comes in at its box `cart`, and its box `gone` owns
/// code the crate does not have, which the check found.
fn shop() -> Generated {
    let node = |name: &str, kind, code: Option<&str>| Node {
        name: name.to_owned(),
        icon: (kind != NodeKind::Part).then(|| "person".to_owned()),
        kind,
        place: None,
        code: code.map(str::to_owned),
        owns: Vec::new(),
    };
    let nodes = [
        ("shop", node("Shop", NodeKind::Part, None)),
        ("buyer", node("Buyer", NodeKind::Outside, None)),
        ("cart", node("Cart", NodeKind::Part, Some("shop"))),
        ("gone", node("Gone", NodeKind::Part, Some("shop/gone"))),
    ];
    let inside = Level {
        area: Some([0, 0, 400, 300]),
        size: None,
        outer: BTreeMap::from([("buyer".to_owned(), Outer(Side::Left, 0))]),
        at: BTreeMap::new(),
        frames: BTreeMap::new(),
        parts: BTreeMap::from([
            ("cart".to_owned(), [20, 20]),
            ("gone".to_owned(), [200, 20]),
        ]),
        lines: vec![line("buyer", "cart")],
        entered: Vec::new(),
    };
    Generated {
        says: "The shop".to_owned(),
        places: BTreeMap::new(),
        nodes: nodes.map(|(id, node)| (id.to_owned(), node)).into(),
        top: Top {
            center: "shop".to_owned(),
            drivers: Vec::new(),
            left: vec!["buyer".to_owned()],
            rows: BTreeMap::new(),
            right: Vec::new(),
            lines: vec![Line {
                both: true,
                ..line("buyer", "shop")
            }],
        },
        levels: BTreeMap::from([("shop".to_owned(), inside)]),
        shared: BTreeMap::new(),
        types: BTreeMap::new(),
        functions: BTreeMap::new(),
        drift: vec![Drift {
            id: "claim-gone:shop/gone".to_owned(),
            kind: DriftKind::Spec,
            nodes: vec!["gone".to_owned()],
            text: "Gone claims shop/gone, which the code no longer has".to_owned(),
            at: Vec::new(),
        }],
        grain: Vec::new(),
        files: BTreeMap::new(),
        slices: Vec::new(),
        states: Vec::new(),
    }
}

/// The boxes of `map`, as it places them, with the files each owns:
/// `cart` the crate's, and `gone` a folder it does not have.
fn boxes_of(map: &Generated) -> Boxes {
    let files = |id: &str| match id {
        "cart" => vec!["src".to_owned()],
        "gone" => vec!["src/gone".to_owned()],
        _ => Vec::new(),
    };
    let lines = |lines: &[Line]| -> Vec<boxes::Line> {
        let line = |line: &Line| boxes::Line {
            from: line.from.clone(),
            to: line.to.clone(),
            both: line.both,
            mutual: line.mutual,
            effect: line.effect,
        };
        lines.iter().map(line).collect()
    };
    let node = |(id, node): (&String, &Node)| {
        let node = boxes::Node {
            outside: node.kind != NodeKind::Part,
            files: files(id),
        };
        (id.clone(), node)
    };
    let level = |(id, level): (&String, &Level)| {
        let level = boxes::Level {
            area: level.area.unwrap(),
            outer: level.outer.clone(),
            parts: level.parts.clone(),
            lines: lines(&level.lines),
        };
        (id.clone(), level)
    };
    let driver = |id: &&String| map.top.drivers.contains(id);
    Boxes {
        nodes: map.nodes.iter().map(node).collect(),
        top: boxes::Top {
            center: map.top.center.clone(),
            drivers: map.top.drivers.clone(),
            left: map
                .top
                .left
                .iter()
                .filter(|id| !driver(id))
                .cloned()
                .collect(),
            right: map.top.right.clone(),
            lines: lines(&map.top.lines),
        },
        levels: map.levels.iter().map(level).collect(),
        shared: BTreeMap::new(),
    }
}

/// The map `shop` of a project that has it and the maps `others`, drawn
/// from the crate's index, as coxd tells it when it is ready.
fn told(others: &[&str]) -> Told {
    told_of(shop(), others)
}

/// The same, of `map`, which the specification tells: with what the
/// crate's index gives of it.
fn told_of(mut map: Generated, others: &[&str]) -> Told {
    let mut index = Index::decode(FIXTURE).unwrap();
    for document in &mut index.documents {
        document.text = LIB.to_owned();
    }
    let found = generate(&index, &boxes_of(&map), "");
    map.nodes.extend(found.nodes);
    map.levels.extend(found.levels);
    map.types = found.types;
    map.functions = found.functions;
    map.slices = found.slices;
    told_as(map, others)
}

/// What coxd tells of `map`, the map `shop` of a project that has it and
/// the maps `others`, once its indexes are ready.
fn told_as(map: Generated, others: &[&str]) -> Told {
    let mut maps: Vec<Named> = others
        .iter()
        .map(|name| Named {
            name: (*name).to_owned(),
            file: format!("directories/{name}/.ael"),
            files_from: String::new(),
            says: format!("The {name}"),
        })
        .collect();
    maps.insert(
        0,
        Named {
            name: "shop".to_owned(),
            file: crate::map::ael::AEL.to_owned(),
            files_from: String::new(),
            says: "The shop".to_owned(),
        },
    );
    Told {
        project: "shop".to_owned(),
        root: PathBuf::from(ROOT),
        maps,
        name: Some("shop".to_owned()),
        file: Some(Path::new(ROOT).join(crate::map::ael::AEL)),
        state: State::Ready,
        whole: true,
        problems: Vec::new(),
        indexes: vec![Indexed {
            directory: String::new(),
            language: Some("Rust".to_owned()),
            indexer: Some("rust-analyzer".to_owned()),
            commit: Some("0123456789abcdef".to_owned()),
            drawn: Some("0123456789abcdef".to_owned()),
            note: None,
            state: IndexState::Ready,
        }],
        map: Some(std::sync::Arc::new(map)),
        tag: None,
        commits: std::sync::Arc::default(),
        changed: BTreeMap::new(),
    }
}

/// What `show_map` answers when called with `arguments`, and coxd tells
/// it `told`, with what the stage was asked.
async fn shown(arguments: Value, told: Told) -> (Result<String, String>, Vec<ToolRequest>) {
    let (requests, mut asked) = unbounded_channel();
    let (chats, mut heard) = unbounded_channel();
    let coxd = tokio::spawn(async move {
        let mut folders = Vec::new();
        while let Some(request) = heard.recv().await {
            if let ChatRequest::Map {
                folder,
                name,
                answer,
            } = request
            {
                folders.push((folder, name));
                let _ = answer.send(Ok(Box::new(told.clone())));
            }
        }
        folders
    });
    let answered = show_map(&arguments, Path::new(ROOT), &requests, &chats).await;
    drop(chats);
    let folders = coxd.await.unwrap();
    assert!(
        folders.iter().all(|(folder, _)| folder == Path::new(ROOT)),
        "the map is asked of the chat's folder: {folders:?}"
    );
    (answered, asked_of(&mut asked))
}

fn asked_of(asked: &mut UnboundedReceiver<ToolRequest>) -> Vec<ToolRequest> {
    let mut all = Vec::new();
    while let Ok(request) = asked.try_recv() {
        all.push(request);
    }
    all
}

/// Where the stage was asked to open the map, if it was.
fn opened_at(asked: &[ToolRequest]) -> Option<(Option<String>, Vec<String>)> {
    match asked {
        [ToolRequest::ShowMap { map, at }] => Some((map.clone(), at.clone())),
        _ => None,
    }
}

#[tokio::test]
async fn shows_the_map_at_its_top_and_tells_what_is_there_and_its_drift() {
    let (answered, asked) = shown(json!({}), told(&[])).await;

    assert_eq!(opened_at(&asked), Some((None, Vec::new())));
    assert_eq!(
        answered.unwrap(),
        "The map of the project is on the stage, open at its top, for the human to see where \
         things are.\n\
         It shows: The shop\n\
         At the top:\n\
         `buyer` Buyer\n\
         `shop` Shop; opens; drift: 1\n\
         Lines: `buyer` ↔ `shop`\n\
         What `ael check` found of the specification, .ael, 1: talk each through with the \
         human, then fix the specification or change the code.\n\
         - `claim-gone:shop/gone`: Gone claims shop/gone, which the code no longer has"
    );
}

#[tokio::test]
async fn opens_the_map_by_the_name_the_project_has_it_under() {
    let (answered, asked) = shown(json!({ "map": "ael" }), told(&[])).await;

    assert_eq!(
        opened_at(&asked),
        Some((Some("shop".to_owned()), Vec::new()))
    );
    assert!(answered.is_ok(), "{answered:?}");
}

#[tokio::test]
async fn opens_inside_a_box_with_its_parts_lines_and_drift() {
    let mut told = told(&[]);
    told.changed.insert(
        "cart".to_owned(),
        Changed {
            files: 1,
            added: 3,
            removed: 1,
        },
    );
    let (answered, asked) = shown(json!({ "at": ["shop"] }), told).await;

    assert_eq!(opened_at(&asked), Some((None, vec!["shop".to_owned()])));
    let answered = answered.unwrap();
    assert!(
        answered.contains(
            "open at `shop` Shop, for the human to see where things are.\n\
             It shows: The shop\n\
             Inside `shop` Shop:\n\
             `cart` Cart (shop); opens on its 1 type; changed: +3 -1 in 1 file\n\
             `gone` Gone (shop/gone); drift: 1\n\
             Lines: `buyer` → `cart`"
        ),
        "{answered}"
    );
}

#[tokio::test]
async fn a_type_opens_the_boxes_above_it_and_tells_its_members() {
    let (answered, asked) = shown(json!({ "at": ["shop/Cart"] }), told(&[])).await;

    assert_eq!(
        opened_at(&asked),
        Some((
            None,
            vec!["shop".to_owned(), "cart".to_owned(), "shop/Cart".to_owned()]
        ))
    );
    let answered = answered.unwrap();
    assert!(
        answered.starts_with(
            "The map of the project is on the stage, open at `shop` Shop › `cart` Cart › \
             `shop/Cart` Cart,"
        ),
        "{answered}"
    );
    assert!(
        answered.contains(
            "\nInside `cart` Cart:\n`shop/Cart` struct Cart: 2 fields, 1 function; Holds the items.\n"
        ),
        "{answered}"
    );
    assert!(
        answered.contains(
            "\nChosen: `shop/Cart` struct Cart, at src/lib.rs:2: Holds the items.\n\
             - field `items`: Vec<String, Global>; used in 1 place, written in 1\n\
             - field `count`: usize; used in 1 place, written in 1\n\
             - function `add`: pub fn add(&mut self, item: String); called from 0 places, calls 2"
        ),
        "{answered}"
    );
}

/// The shop's map with its type in no level, as a type of what a box
/// with boxes inside it owns itself is: `owner` owns it.
fn with_the_type_in_no_level(owner: &str) -> Told {
    let mut told = told(&[]);
    let map = std::sync::Arc::get_mut(told.map.as_mut().unwrap()).unwrap();
    map.levels.remove("cart");
    map.types.get_mut("shop/Cart").unwrap().owner = owner.to_owned();
    told
}

#[tokio::test]
async fn a_type_in_no_level_opens_the_level_of_the_box_that_owns_it() {
    let at = json!({ "at": ["shop/Cart"] });
    let (answered, asked) = shown(at.clone(), with_the_type_in_no_level("shop")).await;
    let way = |way: &[&str]| Some((None, way.iter().map(|id| (*id).to_owned()).collect()));
    assert_eq!(opened_at(&asked), way(&["shop", "shop/Cart"]));
    let answered = answered.unwrap();
    assert!(
        answered.contains(
            "\nInside `shop` Shop:\n\
             `cart` Cart (shop)\n\
             `gone` Gone (shop/gone); drift: 1\n\
             Lines: `buyer` → `cart`\n\
             Chosen: `shop/Cart` struct Cart, at src/lib.rs:2: Holds the items.\n"
        ),
        "{answered}"
    );

    // A function of it goes the same way.
    let function = json!({ "at": ["shop/Cart::add"] });
    let (answered, asked) = shown(function, with_the_type_in_no_level("shop")).await;
    assert_eq!(
        opened_at(&asked),
        way(&["shop", "shop/Cart", "shop/Cart::add"])
    );
    let answered = answered.unwrap();
    assert!(answered.contains("\nInside `shop` Shop:\n"), "{answered}");

    // A box that does not open shows its type in the level it is in, and
    // one at the top there.
    let (answered, asked) = shown(at.clone(), with_the_type_in_no_level("cart")).await;
    assert_eq!(opened_at(&asked), way(&["shop", "shop/Cart"]));
    let answered = answered.unwrap();
    assert!(answered.contains("\nInside `shop` Shop:\n"), "{answered}");
    assert!(!answered.contains("Inside `cart`"), "{answered}");
    let (answered, asked) = shown(at, with_the_type_in_no_level("buyer")).await;
    assert_eq!(opened_at(&asked), way(&["shop/Cart"]));
    let answered = answered.unwrap();
    assert!(
        answered.contains(
            "\nAt the top:\n`buyer` Buyer\n`shop` Shop; opens; drift: 1\n\
             Lines: `buyer` ↔ `shop`\n\
             Chosen: `shop/Cart` struct Cart,"
        ),
        "{answered}"
    );
}

#[tokio::test]
async fn a_function_opens_its_type_and_tells_what_it_calls() {
    let (answered, asked) = shown(json!({ "at": ["cart", "shop/Cart::add"] }), told(&[])).await;

    let (_, at) = opened_at(&asked).unwrap();
    assert_eq!(at, ["shop", "cart", "shop/Cart", "shop/Cart::add"]);
    let answered = answered.unwrap();
    assert!(
        answered.contains(
            "\nThe function `shop/Cart::add`: pub fn add(&mut self, item: String), at \
             src/lib.rs:9; Puts an item in the cart.\n\
             Called from: nowhere\n\
             Calls: none\n\
             Uses fields: Cart.items, writes, Cart.count, writes"
        ),
        "{answered}"
    );
}

#[tokio::test]
async fn a_node_the_map_has_not_is_an_error_naming_its_boxes() {
    let (answered, asked) = shown(json!({ "at": ["nowhere"] }), told(&[])).await;

    assert_eq!(
        answered.unwrap_err(),
        "the map has no node or function `nowhere`; its boxes are: buyer, cart, gone, shop"
    );
    assert!(asked.is_empty(), "the stage is asked nothing");
}

#[tokio::test]
async fn a_box_off_the_way_to_the_last_is_an_error() {
    let (answered, asked) = shown(json!({ "at": ["gone", "shop/Cart"] }), told(&[])).await;

    assert_eq!(
        answered.unwrap_err(),
        "`gone` is not on the way to `shop/Cart`, which opens at `shop` › `cart` › `shop/Cart`"
    );
    assert!(asked.is_empty(), "the stage is asked nothing");
}

#[tokio::test]
async fn a_map_is_shown_by_its_name_and_names_the_projects_other_maps() {
    let (answered, asked) = shown(json!({ "map": "shop" }), told(&["build"])).await;

    assert_eq!(
        opened_at(&asked),
        Some((Some("shop".to_owned()), Vec::new()))
    );
    let answered = answered.unwrap();
    assert!(
        answered.starts_with("The map `shop` of the project is on the stage"),
        "{answered}"
    );
    assert!(
        answered.ends_with("\nThe project's other maps, which `map` shows:\n`build`: The build"),
        "{answered}"
    );
}

#[tokio::test]
async fn a_map_the_project_has_not_is_an_error_naming_those_it_has() {
    let mut told = told(&["build"]);
    told.name = None;
    told.file = None;
    told.map = None;
    told.state = State::None;
    let (answered, asked) = shown(json!({ "map": "gone" }), told).await;

    assert_eq!(
        answered.unwrap_err(),
        "the project has no map `gone`; it has: shop, build"
    );
    assert!(asked.is_empty(), "the stage is asked nothing");
}

#[tokio::test]
async fn tells_how_to_draft_a_map_when_the_project_has_none() {
    let mut told = told(&[]);
    told.maps.clear();
    told.name = None;
    told.file = None;
    told.map = None;
    told.state = State::None;
    let (answered, asked) = shown(json!({}), told).await;

    let answered = answered.unwrap();
    assert!(
        answered.starts_with("The project has no map yet"),
        "{answered}"
    );
    assert!(
        answered.contains("Draft one with the tool `draft_map`"),
        "{answered}"
    );
    assert_eq!(opened_at(&asked), Some((None, Vec::new())));
}

#[tokio::test]
async fn a_specification_that_does_not_read_is_told_with_its_problems() {
    let mut told = told(&[]);
    told.map = None;
    told.state = State::Invalid;
    told.problems = vec!["nodes.cart: unknown field `claim`".to_owned()];
    let (answered, asked) = shown(json!({ "at": ["shop"] }), told).await;

    let answered = answered.unwrap();
    assert!(
        answered.starts_with(
            "The map of the project is on the stage, but the specification it is drawn from, \
             .ael, does not read, as the Map tab says too:\nnodes.cart: unknown field \
             `claim`\nFix it, and show it again. "
        ),
        "{answered}"
    );
    assert_eq!(opened_at(&asked), Some((None, Vec::new())));
}

#[tokio::test]
async fn how_the_indexes_stand_is_told_until_they_are_ready() {
    let mut told = told(&[]);
    told.state = State::Indexing;
    told.indexes[0].state = IndexState::Indexing { since: 0 };
    told.indexes[0].drawn = Some("fedcba9876543210".to_owned());
    told.indexes.push(Indexed {
        directory: "directories/web".to_owned(),
        language: Some("Go".to_owned()),
        indexer: Some("scip-go".to_owned()),
        commit: Some("aaaaaaaaaaaa".to_owned()),
        drawn: None,
        note: None,
        state: IndexState::Missing {
            how: "go is not on Cox's PATH: install Go: https://go.dev/doc/install".to_owned(),
        },
    });
    if let Some(map) = told.map.as_mut().map(std::sync::Arc::make_mut) {
        map.drift.clear();
    }
    let (answered, _) = shown(json!({}), told).await;

    let answered = answered.unwrap();
    assert!(
        answered.contains(
            "\nThe Rust code at 0123456 is being indexed by rust-analyzer: the map is drawn \
             from fedcba9 meanwhile.\n\
             The Go code of directories/web is not in the map: go is not on Cox's PATH: \
             install Go: https://go.dev/doc/install\n"
        ),
        "{answered}"
    );
}

#[tokio::test]
async fn what_the_check_found_of_a_declared_map_is_told_whatever_its_indexes() {
    let mut told = told(&[]);
    told.state = State::Indexing;
    told.indexes[0].state = IndexState::Indexing { since: 0 };
    told.indexes[0].drawn = None;
    if let Some(map) = told.map.as_mut().map(std::sync::Arc::make_mut) {
        map.drift[0].kind = DriftKind::Spec;
    }
    let (answered, _) = shown(json!({}), told).await;

    let answered = answered.unwrap();
    assert!(
        answered.contains(
            "\nThe Rust code at 0123456 is being indexed by rust-analyzer: its boxes show no \
             types or functions until it is done.\n"
        ),
        "{answered}"
    );
    assert!(
        answered.contains("\nWhat `ael check` found of the specification, .ael, 1:"),
        "{answered}"
    );
}

#[tokio::test]
async fn a_declared_map_the_check_found_nothing_of_says_so_whatever_its_indexes() {
    let mut of_ael = declared(told(&[]), Vec::new());
    of_ael.state = State::Indexing;
    of_ael.indexes[0].state = IndexState::Indexing { since: 0 };
    let (answered, _) = shown(json!({}), of_ael).await;

    let answered = answered.unwrap();
    assert!(
        answered.contains("\n`ael check` found nothing wrong with the specification, .ael."),
        "{answered}"
    );
}

#[tokio::test]
async fn a_type_not_there_while_the_code_is_indexed_is_said_to_wait() {
    let mut told = told(&[]);
    told.state = State::Indexing;
    told.indexes[0].state = IndexState::Indexing { since: 0 };
    let (answered, asked) = shown(json!({ "at": ["shop/Basket"] }), told).await;

    assert_eq!(
        answered.unwrap_err(),
        "the map has no node or function `shop/Basket`; its boxes are: buyer, cart, gone, shop; \
         not all the code is indexed yet, so its types and functions may be missing"
    );
    assert!(asked.is_empty(), "the stage is asked nothing");
}

#[tokio::test]
async fn drift_on_what_is_shown_comes_first_and_the_rest_is_counted() {
    let mut told = told(&[]);
    if let Some(map) = told.map.as_mut().map(std::sync::Arc::make_mut) {
        let gone = map.drift.remove(0);
        for number in 0..20 {
            map.drift.push(Drift {
                id: format!("unowned:far/{number}"),
                kind: DriftKind::Spec,
                nodes: vec!["far".to_owned()],
                text: format!("No box claims far/{number}"),
                at: Vec::new(),
            });
        }
        // Last, but on a box the level shows.
        map.drift.push(gone);
    }
    let (answered, _) = shown(json!({ "at": ["shop"] }), told).await;

    let answered = answered.unwrap();
    let listed: Vec<&str> = answered
        .lines()
        .filter(|line| line.starts_with("- `"))
        .collect();
    assert_eq!(listed.len(), DRIFT_TOLD, "{answered}");
    assert!(
        listed[0].starts_with("- `claim-gone:shop/gone`"),
        "{answered}"
    );
    assert!(
        answered.contains("\n- and 6 more, in the Map tab's Findings list"),
        "{answered}"
    );
}

#[tokio::test]
async fn where_the_code_is_not_laid_out_as_told_follows_what_the_check_found() {
    let mut told = told(&[]);
    if let Some(map) = told.map.as_mut().map(std::sync::Arc::make_mut) {
        let laid = |id: &str, kind, nodes: &[&str]| Drift {
            id: id.to_owned(),
            kind,
            nodes: nodes.iter().map(|node| (*node).to_owned()).collect(),
            text: format!("Of {id}"),
            at: vec![Site {
                file: "src/cart.rs".to_owned(),
                line: 7,
                within: "add".to_owned(),
            }],
        };
        let dependency = |from: &str, to: &str| DriftKind::UndeclaredDependency {
            from: from.to_owned(),
            to: to.to_owned(),
            times: 1,
            files: 1,
            first: "Cart".to_owned(),
        };
        let mixed = DriftKind::MixedModules { trees: Vec::new() };
        map.drift.extend([
            laid("mixed-modules:far", mixed, &["far"]),
            laid(
                "undeclared-dependency:far->cart",
                dependency("far", "cart"),
                &["far"],
            ),
            laid(
                "undeclared-dependency:cart->far",
                dependency("cart", "far"),
                &["cart"],
            ),
        ]);
    }
    let (answered, _) = shown(json!({ "at": ["shop"] }), told).await;

    let answered = answered.unwrap();
    let (checked, laid) = answered
        .split_once("\nDrift, where the indexes show `.ael/` and the code disagree, ")
        .unwrap_or_else(|| panic!("{answered}"));
    assert!(
        checked.contains("\nWhat `ael check` found of the specification, .ael, 1:"),
        "{answered}"
    );
    assert!(
        laid.starts_with(
            "3: 1 mixed-modules, 2 undeclared-dependency. None of it fails a check: talk each \
             through with the human, then say it in the specification or move the code.\n\
             - `undeclared-dependency:cart->far`: Of undeclared-dependency:cart->far; at \
             src/cart.rs:7 in add\n\
             - `mixed-modules:far`: Of mixed-modules:far"
        ),
        "what is on a box the level shows first: {answered}"
    );
    assert!(!answered.contains("Code grain"), "{answered}");
}

/// Something found of the grain of the shop's code, on `node`.
fn grain(id: &str, kind: GrainKind, node: &str) -> Grain {
    Grain {
        id: id.to_owned(),
        kind,
        nodes: vec![node.to_owned()],
        text: format!("Of {id}"),
        at: vec![Site {
            file: "src/lib.rs".to_owned(),
            line: 2,
            within: String::new(),
        }],
    }
}

/// What a box of the shop does, beside something else.
fn responsibility(lead: &str) -> Responsibility {
    Responsibility {
        lead: lead.to_owned(),
        modules: Vec::new(),
        types: 2,
        functions: 4,
        callers: Vec::new(),
        uses: Vec::new(),
    }
}

/// The shop's map with a module of the cart's that mixes two things, a level
/// of its box `gone` that is crowded, and modules of the cart's that no
/// component follows.
fn with_grain() -> Told {
    let mut told = told(&[]);
    let map = std::sync::Arc::make_mut(told.map.as_mut().unwrap());
    let mixed = GrainKind::MixedResponsibilities {
        module: "shop".to_owned(),
        responsibilities: vec![responsibility("add"), responsibility("pay")],
    };
    let crowded = GrainKind::CrowdedLevel {
        parts: 18,
        crowding: Vec::new(),
    };
    map.grain = vec![
        grain("crowded-level:gone", crowded, "gone"),
        grain("mixed-responsibilities:cart", mixed, "cart"),
    ];
    map.drift.push(Drift {
        id: "unsplit-submodules:cart".to_owned(),
        kind: DriftKind::UnsplitSubmodules {
            responsibilities: vec![responsibility("add"), responsibility("pay")],
        },
        nodes: vec!["cart".to_owned()],
        text: "Of unsplit-submodules:cart".to_owned(),
        at: Vec::new(),
    });
    told
}

#[tokio::test]
async fn the_grain_of_the_code_is_told_apart_from_the_drift_and_after_it() {
    let (answered, _) = shown(json!({ "at": ["shop"] }), with_grain()).await;

    let answered = answered.unwrap();
    assert!(
        answered.ends_with(
            "\nWhat `ael check` found of the specification, .ael, 1: talk each through with \
             the human, then fix the specification or change the code.\n\
             - `claim-gone:shop/gone`: Gone claims shop/gone, which the code no longer has\n\
             Drift, where the indexes show `.ael/` and the code disagree, 1: 1 \
             unsplit-submodules. None of it fails a check: talk each through with the human, \
             then say it in the specification or move the code.\n\
             - `unsplit-submodules:cart`: Of unsplit-submodules:cart\n\
             Code grain, 2: 1 crowded-level, 1 mixed-responsibilities. This is no drift: `.ael/` shows \
             the code as it is, and the code itself mixes what is apart there. Change the code, \
             then the specification with it, if the human wants it finer.\n\
             - `crowded-level:gone`: Of crowded-level:gone; at src/lib.rs:2\n\
             - `mixed-responsibilities:cart`: Of mixed-responsibilities:cart; at src/lib.rs:2"
        ),
        "{answered}"
    );
}

#[tokio::test]
async fn the_grain_of_a_map_with_no_drift_is_no_drift() {
    let mut told = with_grain();
    std::sync::Arc::make_mut(told.map.as_mut().unwrap())
        .drift
        .clear();
    let (answered, _) = shown(json!({}), told).await;

    let answered = answered.unwrap();
    assert!(
        answered.contains(
            "\n`ael check` found nothing wrong with the specification, .ael.\n\
             Code grain, 2: 1 crowded-level, 1 mixed-responsibilities."
        ),
        "{answered}"
    );
    assert!(!answered.contains("Drift, where"), "{answered}");
}

#[tokio::test]
async fn a_box_tells_the_drift_and_the_grain_on_it_and_inside_it() {
    let (answered, _) = shown(json!({}), with_grain()).await;
    let answered = answered.unwrap();
    assert!(
        answered.contains("\n`shop` Shop; opens; drift: 2; code grain: 2\n"),
        "a closed box counts what is inside it: {answered}"
    );

    let (answered, _) = shown(json!({ "at": ["shop"] }), with_grain()).await;
    let answered = answered.unwrap();
    assert!(
        answered.contains(
            "\n`cart` Cart (shop); opens on its 1 type; drift: 1; code grain: 1\n\
             `gone` Gone (shop/gone); drift: 1; code grain: 1\n"
        ),
        "{answered}"
    );
}

#[tokio::test]
async fn what_is_told_one_by_one_is_counted_over_the_check_the_drift_and_the_grain() {
    let mut told = with_grain();
    let map = std::sync::Arc::make_mut(told.map.as_mut().unwrap());
    let crowded = GrainKind::CrowdedLevel {
        parts: 18,
        crowding: Vec::new(),
    };
    for number in 0..DRIFT_TOLD {
        let id = format!("crowded-level:far_{number}");
        map.grain.push(grain(&id, crowded.clone(), "far"));
    }
    let (answered, _) = shown(json!({}), told).await;

    let answered = answered.unwrap();
    let listed = answered.lines().filter(|line| line.starts_with("- `"));
    assert_eq!(listed.count(), DRIFT_TOLD, "{answered}");
    assert!(
        answered.ends_with(
            "\n- and 4 more, in the Map tab's Findings list, as the next show_map at the boxes \
             they are on tells"
        ),
        "{answered}"
    );
}

#[tokio::test]
async fn callers_are_told_a_function_once_and_tests_as_a_count() {
    let mut told = told(&[]);
    let called = |line, within: &str, function: Option<&str>, test| Use {
        file: "src/lib.rs".to_owned(),
        line,
        within: within.to_owned(),
        declaration: false,
        function: function.map(str::to_owned),
        module: "shop".to_owned(),
        node: Some("cart".to_owned()),
        test,
        writes: false,
    };
    if let Some(map) = told.map.as_mut().map(std::sync::Arc::make_mut) {
        let add = &mut map.types.get_mut("shop/Cart").unwrap().functions[0];
        add.uses = vec![
            called(20, "Shop::buy", Some("shop/Shop::buy"), false),
            called(21, "Shop::buy", Some("shop/Shop::buy"), false),
            called(30, "checkout", None, false),
            called(40, "adds", None, true),
            called(41, "adds", None, true),
        ];
    }
    let (answered, _) = shown(json!({ "at": ["shop/Cart::add"] }), told).await;

    let answered = answered.unwrap();
    assert!(
        answered.contains(
            "\nCalled from: Shop::buy at src/lib.rs:20 (2 times), checkout at src/lib.rs:30; and \
             2 places in tests\n"
        ),
        "{answered}"
    );
}

/// The map with two drivers: the buyer, who comes in at the cart, and
/// the clerk, who comes in at the box that owns nothing.
fn driven() -> Told {
    let mut map = shop();
    let mut clerk = map.nodes["buyer"].clone();
    clerk.name = "Clerk".to_owned();
    map.nodes.insert("clerk".to_owned(), clerk);
    map.top.drivers = vec!["buyer".to_owned(), "clerk".to_owned()];
    map.top.left.clone_from(&map.top.drivers);
    map.top.lines.insert(0, line("clerk", "shop"));
    let inside = map.levels.get_mut("shop").unwrap();
    inside
        .outer
        .insert("clerk".to_owned(), Outer(Side::Left, 100));
    inside.lines.push(line("clerk", "gone"));
    told_of(map, &[])
}

#[tokio::test]
async fn a_map_with_drivers_tells_who_starts_it_until_one_is_named() {
    let (answered, asked) = shown(json!({}), driven()).await;
    assert_eq!(opened_at(&asked), Some((None, Vec::new())));
    let answered = answered.unwrap();
    assert!(
        answered.contains(
            "Its top names who starts the project working, and the map is shown for one of \
             them at a time, what that driver sets working. Show it again with `driver`:\n\
             `buyer` Buyer: 1 box, 1 of 1 type, 1 of them its own\n\
             `clerk` Clerk: 1 box, 0 of 1 type, 0 of them its own\n\
             `*`: all of the map, whoever starts it"
        ),
        "{answered}"
    );
    assert!(!answered.contains("At the top:"), "{answered}");
}

#[tokio::test]
async fn a_driver_named_opens_what_it_sets_working() {
    let (answered, asked) = shown(json!({ "driver": "buyer", "at": ["shop"] }), driven()).await;
    assert_eq!(
        opened_at(&asked),
        Some((None, vec!["buyer".to_owned(), "shop".to_owned()]))
    );
    let answered = answered.unwrap();
    assert!(
        answered.contains("It is shown as `buyer` sets it working: 1 box, "),
        "{answered}"
    );
    assert!(
        answered.contains("The map's other drivers: `clerk`; `*` is all of it."),
        "{answered}"
    );
    // The box the buyer does not reach is not there.
    assert!(
        answered.contains("Inside `shop` Shop:\n`cart` Cart (shop); opens on its "),
        "{answered}"
    );
    assert!(!answered.contains("`gone` Gone"), "{answered}");

    // With no driver named, what `at` names says whose slice opens: the
    // first that shows it.
    let (answered, asked) = shown(json!({ "at": ["shop/Cart"] }), driven()).await;
    assert_eq!(
        opened_at(&asked).unwrap().1,
        ["buyer", "shop", "cart", "shop/Cart"]
    );
    assert!(answered.unwrap().contains("as `buyer` sets it working"));

    // All of the map, whoever starts it.
    let (answered, asked) = shown(json!({ "driver": "*", "at": ["shop"] }), driven()).await;
    assert_eq!(opened_at(&asked).unwrap().1, ["*", "shop"]);
    let answered = answered.unwrap();
    assert!(answered.contains("`gone` Gone"), "{answered}");
    assert!(!answered.contains("sets it working"), "{answered}");
}

#[tokio::test]
async fn a_driver_that_does_not_reach_what_is_asked_says_who_does() {
    let (answered, asked) =
        shown(json!({ "driver": "clerk", "at": ["shop/Cart"] }), driven()).await;
    assert!(asked.is_empty());
    assert_eq!(
        answered.unwrap_err(),
        "`shop/Cart` is not in what `clerk` sets working; it is in what `buyer` sets working"
    );

    let (answered, _) = shown(json!({ "driver": "nobody" }), driven()).await;
    assert_eq!(
        answered.unwrap_err(),
        "the map has no driver `nobody`; its drivers are: `buyer`, `clerk`, and `*` is all of it"
    );

    // A map with no drivers is shown whole, as it was.
    let (answered, _) = shown(json!({ "driver": "buyer" }), told(&[])).await;
    assert_eq!(
        answered.unwrap_err(),
        "the map's top names no drivers, so it is shown whole: leave `driver` out"
    );
}

/// The map with two places, a line that does what cannot be taken
/// back, and a state kept in the cart, which the specification lists
/// the cart alone to write.
fn shared() -> Told {
    let mut map = shop();
    let place = |name: &str| Place {
        name: name.to_owned(),
    };
    map.places = BTreeMap::from([
        ("cloud".to_owned(), place("Cloud")),
        ("home".to_owned(), place("Home")),
        ("spare".to_owned(), place("Spare")),
    ]);
    map.nodes.get_mut("shop").unwrap().place = Some("cloud".to_owned());
    map.nodes.get_mut("buyer").unwrap().place = Some("home".to_owned());
    map.levels.get_mut("shop").unwrap().lines[0].effect = Some(Effect::Irreversible);
    map.states = vec![cox_map::generated::State {
        id: "items".to_owned(),
        name: "Items".to_owned(),
        node: "cart".to_owned(),
        rule: None,
        types: vec!["shop/Cart".to_owned()],
        changing: vec!["shop/Cart::add".to_owned()],
        allowed: vec![Allowed {
            node: "cart".to_owned(),
            rule: None,
        }],
        drivers: None,
        writers: Vec::new(),
    }];
    told_of(map, &[])
}

#[tokio::test]
async fn tells_the_places_the_lines_with_an_effect_and_who_writes_each_state() {
    let (answered, _) = shown(json!({ "at": ["shop"] }), shared()).await;
    let answered = answered.unwrap();
    assert!(
        answered.contains(
            "Lines: `buyer` → `cart`, irreversible\n\
             Places, where the boxes run, each a process, a device or a service that fails as \
             one, with the nodes in it, and all inside them:\n\
             - `cloud` Cloud: `shop`\n\
             - `home` Home: `buyer`\n\
             - `spare` Spare: nothing\n\
             Lines with an effect, what is done once the line's `to` has taken what it \
             carries: `irreversible`, outside the project and not to be taken back:\n\
             - `buyer` → `cart`, inside `shop`: irreversible\n\
             States, what the boxes share and change, each with every box whose code writes \
             it: a place outside the state's own code that writes a field of its types, or \
             calls a function that changes it.\n\
             - `items` Items, kept in `cart` Cart: 1 type, changed by 1 function; writers \
             listed: `cart`\n  \
             - no code outside its own writes it\n\
             What `ael check` found"
        ),
        "{answered}"
    );

    // Writers are told box by box: how much each writes, whether the
    // specification lists it, and, of a map with drivers, who reaches it.
    let mut told = driven();
    let writer = |node: &str, owner: Option<&str>, listed: bool, drivers: &[&str]| Writer {
        node: node.to_owned(),
        owner: owner.map(str::to_owned),
        listed,
        drivers: drivers.iter().map(|id| (*id).to_owned()).collect(),
        sites: vec![Write {
            file: "src/lib.rs".to_owned(),
            line: 9,
            within: "Cart::add".to_owned(),
            function: None,
            writes: "Cart.items".to_owned(),
            key: None,
        }],
    };
    let mut map = Generated::clone(told.map.as_ref().unwrap());
    let mut state = shared().map.unwrap().states[0].clone();
    state.rule = Some("uses Cart/add".to_owned());
    state.drivers = Some(vec!["buyer".to_owned()]);
    state.writers = vec![
        writer("shop/util", None, false, &[]),
        writer("shop/Cart", Some("cart"), true, &["buyer"]),
        writer("cart", Some("cart"), false, &["clerk", "buyer"]),
        writer("gone", Some("gone"), false, &[]),
    ];
    map.states.push(state);
    told.map = Some(map.into());
    told.state = State::Incomplete;
    let (answered, _) = shown(json!({}), told).await;
    let answered = answered.unwrap();
    assert!(
        answered.contains(
            "calls a function that changes it.\n\
             - `items` Items, kept in `cart` Cart (uses Cart/add): 1 type, changed by 1 \
             function; writers listed: `cart`; drivers listed: `buyer`\n  \
             - `cart` Cart: 2 places in 2 nodes, listed, but for `cart`; reached by `buyer`, \
             `clerk`\n  \
             - `gone` Gone: 1 place in 1 node, not listed; reached by no driver\n  \
             - `shop/util`, which no box owns: 1 place in 1 node, not listed; reached by no \
             driver"
        ),
        "{answered}"
    );
    // A map that says none of them tells none.
    let (answered, _) = shown(json!({ "at": ["shop"] }), self::told(&[])).await;
    let answered = answered.unwrap();
    for word in ["Places,", "Lines with an effect", "States,"] {
        assert!(!answered.contains(word), "{answered}");
    }
}

/// `told` as the map an AEL repository declares, of which `ael check`
/// found `found`.
fn declared(mut told: Told, found: Vec<Drift>) -> Told {
    let mut map = (**told.map.as_ref().unwrap()).clone();
    map.drift = found;
    told.map = Some(std::sync::Arc::new(map));
    told
}

#[tokio::test]
async fn what_ael_check_found_of_a_declared_map_is_told_one_by_one() {
    let unowned = Drift {
        id: "spec:bind/unowned-file:".to_owned(),
        kind: DriftKind::Spec,
        nodes: Vec::new(),
        text: "bind/unowned-file (error): source file `lib/b.ts` has no component ownership \
               glob"
            .to_owned(),
        at: vec![Site {
            file: "lib/b.ts".to_owned(),
            line: 1,
            within: String::new(),
        }],
    };
    let (answered, _) = shown(json!({}), declared(told(&[]), vec![unowned])).await;

    let answered = answered.unwrap();
    assert!(
        answered.contains(
            "\nWhat `ael check` found of the specification, .ael, 1: talk each through with \
             the human, then fix the specification or change the code.\n\
             - `spec:bind/unowned-file:`: bind/unowned-file (error): source file `lib/b.ts` \
             has no component ownership glob; at lib/b.ts:1"
        ),
        "{answered}"
    );
}

#[tokio::test]
async fn a_declared_map_is_told_with_what_cox_left_out_of_it() {
    let mut told = declared(told(&[]), Vec::new());
    told.problems = vec![
        "the C4Role of `ghost` names `component.ghost` as its target, and `.ael/` has no such \
         component"
            .to_owned(),
    ];
    let (answered, _) = shown(json!({}), told).await;

    let answered = answered.unwrap();
    assert!(
        answered.contains("\n`ael check` found nothing wrong with the specification, .ael."),
        "{answered}"
    );
    assert!(
        answered.ends_with(
            "\nWhat Cox left out of the map, 1: fix each where it is said, and show the map \
             again.\n\
             - the C4Role of `ghost` names `component.ghost` as its target, and `.ael/` has no \
             such component"
        ),
        "{answered}"
    );
}

/// The text of the prompt `make_map` with `arguments`, with the human's
/// workflow in `workflow`.
fn make_map_says(workflow: Option<&Path>, arguments: &serde_json::Value) -> String {
    make_map_says_in(workflow, arguments, Path::new(ROOT))
}

/// As [`make_map_says`], for a chat that works in `cwd`.
fn make_map_says_in(workflow: Option<&Path>, arguments: &serde_json::Value, cwd: &Path) -> String {
    let got = make_map_in(workflow, arguments, cwd).unwrap();
    got["messages"][0]["content"]["text"]
        .as_str()
        .unwrap()
        .to_owned()
}

#[test]
fn the_map_prompt_is_filled_with_its_argument_or_its_default() {
    let given = make_map_says(
        None,
        &json!({ "around": "store staff, and the card network" }),
    );
    assert!(
        given.starts_with(
            "Make the C4 map of this repository with me. Who uses the system and what is \
             around it, as I know it already: store staff, and the card network."
        ),
        "{given}"
    );
    assert!(!given.contains("{around}"), "{given}");
    // It has the agent sort the repository and settle what is around
    // the system before it writes a component, and check the map
    // against what each depth holds last.
    let sorts = given.find("Sort the repository").unwrap();
    let settles = given
        .find("Settle the system and what is around it")
        .unwrap();
    let writes = given.find("Write the components in `.ael/`").unwrap();
    let checks = given
        .find("Check the map against what each depth holds")
        .unwrap();
    assert!(sorts < settles && settles < writes && writes < checks);
    let (before, placed) = given.rsplit_once("\n\n").unwrap();
    assert!(before.ends_with(C4_FORMAT.trim_end()), "the format");
    assert!(
        placed.starts_with("`.ael/` and `.cox/` are at the repository's root, `/work/shop/`"),
        "{placed}"
    );
    assert!(placed.contains("`git status`"), "{placed}");

    let defaulted = make_map_says(None, &json!({}));
    assert!(
        defaulted.starts_with(
            "Make the C4 map of this repository with me. Who uses the system and what is \
             around it, as I know it already: for us to settle together."
        ),
        "{defaulted}"
    );
    assert_eq!(make_map_says(None, &json!({ "around": " " })), defaulted);
    assert_eq!(
        make_map_in(None, &json!({ "around": 3 }), Path::new(ROOT)).unwrap_err(),
        "around is to be a string"
    );
}

#[test]
fn the_format_of_a_c4_map_names_the_package_cox_by_the_version_a_draft_writes() {
    let version = crate::map::ael::draft::PACKAGE;
    let depends = format!(
        "cox = {{ git = \"https://github.com/tennashi/cox\", tag = \"kcl-cox-v{version}\", \
         version = \"{version}\" }}"
    );
    assert!(C4_FORMAT.contains(&depends), "{depends}");
    assert!(
        C4_FORMAT.contains(&format!("git_tag = \"kcl-cox-v{version}\"")),
        "the lock"
    );
}

#[test]
fn the_map_prompt_is_the_humans_once_they_keep_one_with_the_format_still_after_it() {
    let workflow = crate::testing::TempDir::new();
    let arguments = json!({ "around": "buyers" });
    let own = make_map_says(Some(workflow.path()), &arguments);
    assert_eq!(own, make_map_says(None, &arguments));

    std::fs::create_dir_all(workflow.path().join("map")).unwrap();
    std::fs::write(
        workflow.path().join("map/make.md"),
        "Draw the system for {around}.\n",
    )
    .unwrap();

    let placed = crate::contracts::named::Project::of(Path::new(ROOT)).ael_told();
    assert_eq!(
        make_map_says(Some(workflow.path()), &arguments),
        format!(
            "Draw the system for buyers.\n\n{}\n\n{placed}",
            C4_FORMAT.trim_end()
        )
    );

    std::fs::remove_file(workflow.path().join("map/make.md")).unwrap();
    assert_eq!(make_map_says(Some(workflow.path()), &arguments), own);
}

#[test]
fn a_map_prompt_the_human_keeps_still_ends_with_where_the_project_keeps_the_specification() {
    let workflow = crate::testing::TempDir::new();
    std::fs::create_dir_all(workflow.path().join("map")).unwrap();
    std::fs::write(
        workflow.path().join("map/make.md"),
        "Write `.ael/` at the repository's root.\n",
    )
    .unwrap();
    let project = crate::testing::TempDir::new();
    let root = project.path();
    let worktree = root.join("worktrees/shop/fix-retry");
    for checkout in [&root.join("directories/shop"), &worktree] {
        std::fs::create_dir_all(checkout.join(".git")).unwrap();
        std::fs::create_dir_all(checkout.join("apps/core")).unwrap();
    }
    let says = |cwd: &Path| make_map_says_in(Some(workflow.path()), &json!({}), cwd);
    let ends = |text: &str| text.rsplit_once("\n\n").unwrap().1.to_owned();

    crate::placement::Placement::Project.keep(root).unwrap();
    let spec = format!("`{}/`", root.join("ael/shop").display());
    // From a folder of the worktree too: it is of the repository.
    for cwd in [&worktree, &worktree.join("apps/core")] {
        let placed = ends(&says(cwd));
        assert!(
            placed.contains(&format!("`.ael/` and `.cox/` are in {spec}")),
            "{placed}"
        );
        assert!(
            placed.contains(&format!("`{}/`", worktree.display())),
            "{placed}"
        );
        assert!(placed.contains("written in a checkout"), "{placed}");
        assert!(placed.contains("nothing of it to see with `git status`"));
    }
    // A chat in the project's folder is told of each repository.
    let placed = ends(&says(root));
    assert!(placed.contains(&spec), "{placed}");

    crate::placement::Placement::Repository.keep(root).unwrap();
    let placed = ends(&says(&worktree));
    assert!(
        placed.starts_with(&format!(
            "`.ael/` and `.cox/` are at the repository's root, `{}/`",
            worktree.display()
        )),
        "{placed}"
    );
    assert!(!placed.contains(&spec), "{placed}");
    assert!(placed.contains("See with `git status`"), "{placed}");
}

/// The shop with a kit, a library that its core and its printer driver
/// both hold (see [`Kitted`]), as coxd tells its map: with `parts`, the
/// kit has two components inside it; without, it owns a type, on which
/// it opens under each of the two.
fn kitted(parts: bool) -> Told {
    let bundle = Kitted::new(parts).bundle();
    let mut map = crate::map::ael::map::generated(&bundle, &[], &crate::map::ael::Shown::default());
    if !parts {
        let types = Level {
            area: None,
            size: Some([300, 200]),
            outer: BTreeMap::new(),
            at: BTreeMap::new(),
            frames: BTreeMap::new(),
            parts: BTreeMap::from([("kit/Code".to_owned(), [20, 20])]),
            lines: Vec::new(),
            entered: Vec::new(),
        };
        let under = ["core", "printer_driver"].map(|holder| (holder.to_owned(), types.clone()));
        map.shared.insert("kit".to_owned(), under.into());
        let node = Node {
            name: "Code".to_owned(),
            icon: None,
            kind: NodeKind::Type,
            place: None,
            code: Some("struct".to_owned()),
            owns: Vec::new(),
        };
        map.nodes.insert("kit/Code".to_owned(), node);
        let ty = Type {
            id: "kit/Code".to_owned(),
            name: "Code".to_owned(),
            module: "kit".to_owned(),
            owner: "kit".to_owned(),
            kind: "struct".to_owned(),
            file: "packages/kit/code.ts".to_owned(),
            line: 3,
            doc: String::new(),
            fields: Vec::new(),
            functions: Vec::new(),
            uses: Vec::new(),
            code: Vec::new(),
        };
        map.types.insert("kit/Code".to_owned(), ty);
    }
    told_as(map, &[])
}

fn way(way: &[&str]) -> (Option<String>, Vec<String>) {
    (None, way.iter().map(|id| (*id).to_owned()).collect())
}

#[tokio::test]
async fn a_library_opens_under_the_first_box_that_holds_it_or_the_one_named_before_it() {
    let (answered, asked) = shown(json!({ "at": ["kit"] }), kitted(true)).await;
    assert_eq!(opened_at(&asked), Some(way(&["shop", "core", "kit"])));
    let answered = answered.unwrap();
    assert!(
        answered.contains(
            "open at `shop` Shop › `core` Store core › `kit` Kit, for the human to see where \
             things are.\n\
             It shows: Shop, as `.ael/` tells it\n\
             Inside `kit` Kit, as `core` holds it:\n\
             `kit_codes` Kit codes (codes)\n\
             `kit_paper` Kit paper (paper)\n\
             Lines: `kit_codes` → `kit_paper`, `kit_paper` → `ledger`, `slips` → `kit_codes`"
        ),
        "{answered}"
    );

    let at = json!({ "at": ["printer_driver", "kit"] });
    let (answered, asked) = shown(at, kitted(true)).await;
    assert_eq!(
        opened_at(&asked),
        Some(way(&["shop", "printer_driver", "kit"]))
    );
    let answered = answered.unwrap();
    assert!(
        answered.contains(
            "Inside `kit` Kit, as `printer_driver` holds it:\n\
             `kit_codes` Kit codes (codes)\n\
             `kit_paper` Kit paper (paper)\n\
             Lines: `kit_codes` → `kit_paper`, `kit_paper` → `ledger`, `spool` → `kit_paper`"
        ),
        "{answered}"
    );

    // A box inside it goes the same two ways.
    let at = json!({ "at": ["printer_driver", "kit_paper"] });
    let (answered, asked) = shown(at, kitted(true)).await;
    assert_eq!(
        opened_at(&asked),
        Some(way(&["shop", "printer_driver", "kit", "kit_paper"]))
    );
    let answered = answered.unwrap();
    assert!(
        answered.contains("as `printer_driver` holds it:")
            && answered.contains("\nChosen:\n`kit_paper` Kit paper"),
        "{answered}"
    );

    // A box that holds it not is on no way to it.
    let (answered, asked) = shown(json!({ "at": ["orders", "kit"] }), kitted(true)).await;
    assert_eq!(
        answered.unwrap_err(),
        "`orders` is not on the way to `kit`, which opens at `shop` › `core` › `kit`, or at \
         `shop` › `printer_driver` › `kit`"
    );
    assert!(asked.is_empty());
}

#[tokio::test]
async fn a_level_tells_of_a_library_in_it_which_boxes_hold_it() {
    let (answered, asked) = shown(json!({ "at": ["printer_driver"] }), kitted(true)).await;
    assert_eq!(opened_at(&asked), Some(way(&["shop", "printer_driver"])));
    let answered = answered.unwrap();
    assert!(
        answered.contains(
            "Inside `printer_driver` Printer driver:\n\
             `spool` Spool (spool)\n\
             `kit` Kit (packages/kit); a library, the same box in `core`, `printer_driver`: \
             put one of them before it in `at` to open it there; opens\n\
             Lines: `kit` → `ledger`, `spool` → `kit`"
        ),
        "{answered}"
    );
    // The system's level has no library.
    let (answered, _) = shown(json!({ "at": ["shop"] }), kitted(true)).await;
    let answered = answered.unwrap();
    assert!(
        answered.contains(
            "Inside `shop` Shop:\n\
             `core` Store core (Bun container); opens\n\
             `printer_driver` Printer driver (apps/printer/src); opens\n\
             Lines:"
        ),
        "{answered}"
    );
}

#[tokio::test]
async fn a_type_of_a_library_opens_through_a_box_that_holds_it() {
    let (answered, asked) = shown(json!({ "at": ["kit/Code"] }), kitted(false)).await;
    assert_eq!(
        opened_at(&asked),
        Some(way(&["shop", "core", "kit", "kit/Code"]))
    );
    let answered = answered.unwrap();
    assert!(
        answered.contains(
            "Inside `kit` Kit, as `core` holds it:\n\
             `kit/Code` struct Code: 0 fields, 0 functions\n\
             Chosen: `kit/Code` struct Code, at packages/kit/code.ts:3"
        ),
        "{answered}"
    );
    let at = json!({ "at": ["printer_driver", "kit/Code"] });
    let (answered, asked) = shown(at, kitted(false)).await;
    assert_eq!(
        opened_at(&asked),
        Some(way(&["shop", "printer_driver", "kit", "kit/Code"]))
    );
    let answered = answered.unwrap();
    assert!(
        answered.contains("Inside `kit` Kit, as `printer_driver` holds it:\n`kit/Code` struct"),
        "{answered}"
    );
    // The level that holds it says that it opens on its type.
    let (answered, _) = shown(json!({ "at": ["core"] }), kitted(false)).await;
    let answered = answered.unwrap();
    assert!(
        answered
            .contains("put one of them before it in `at` to open it there; opens on its 1 type\n"),
        "{answered}"
    );
}

/// The shop driven, whose cart has beside its type the function `pay`, of
/// no type, that `Cart` is named in, and which the buyer reaches.
fn with_a_function() -> Told {
    with_one("pay", "function")
}

/// The same, the function being named `name` and its card saying that it is
/// `what`.
fn with_one(name: &str, what: &str) -> Told {
    let pay = format!("shop::{name}");
    let mut map = std::sync::Arc::unwrap_or_clone(driven().map.unwrap());
    let function = Function {
        key: pay.clone(),
        name: name.to_owned(),
        implements: None,
        sig: "pub fn pay(cart: &Cart)".to_owned(),
        file: "src/lib.rs".to_owned(),
        line: 40,
        doc: "Pays for the cart.".to_owned(),
        uses: Vec::new(),
        calls: Vec::new(),
        code: None,
    };
    let free = FreeFunction {
        module: "shop".to_owned(),
        owner: "cart".to_owned(),
        function,
        fields: Vec::new(),
        functions: Vec::new(),
    };
    map.functions.insert(pay.clone(), free);
    let node = Node {
        name: name.to_owned(),
        icon: None,
        kind: NodeKind::Function,
        place: None,
        code: Some(what.to_owned()),
        owns: Vec::new(),
    };
    map.nodes.insert(pay.clone(), node);
    let buyers = &mut map.slices[0];
    buyers.functions = 1;
    for levels in [&mut map.levels, &mut buyers.levels] {
        let cart = levels.get_mut("cart").unwrap();
        cart.parts.insert(pay.clone(), [400, 56]);
    }
    told_as(map, &[])
}

#[tokio::test]
async fn a_function_of_no_type_is_told_and_opened_as_a_type_is() {
    let (answered, _) = shown(json!({}), with_a_function()).await;
    let answered = answered.unwrap();
    assert!(
        answered.contains("`buyer` Buyer: 1 box, 1 of 1 type and 1 of 1 function of no type, "),
        "{answered}"
    );
    let (answered, _) = shown(json!({ "at": ["shop"] }), with_a_function()).await;
    let answered = answered.unwrap();
    assert!(
        answered.contains("`cart` Cart (shop); opens on its 1 type and 1 function"),
        "{answered}"
    );

    let (answered, asked) = shown(json!({ "at": ["shop::pay"] }), with_a_function()).await;
    assert_eq!(
        opened_at(&asked).unwrap().1,
        ["buyer", "shop", "cart", "shop::pay"]
    );
    let answered = answered.unwrap();
    assert!(
        answered.contains("\n`shop::pay` function pay: used in 0 places; Pays for the cart."),
        "{answered}"
    );
    assert!(
        answered.contains(
            "\nChosen: The function `shop::pay`: pub fn pay(cart: &Cart), at src/lib.rs:40; \
             Pays for the cart.\nCalled from: nowhere\n"
        ),
        "{answered}"
    );
}

#[tokio::test]
async fn a_route_is_told_as_one_and_opened_by_its_id_whatever_its_path_is_written_with() {
    for name in [
        "GET /brands",
        "GET|POST /brands/:id{[0-9]+}/*",
        "ALL ${base}/v1.0/a::b",
    ] {
        let id = format!("shop::{name}");
        let (answered, asked) = shown(json!({ "at": [id] }), with_one(name, "route")).await;
        assert_eq!(
            opened_at(&asked).unwrap().1,
            ["buyer", "shop", "cart", id.as_str()]
        );
        let answered = answered.unwrap();
        for told in [
            format!("\n`{id}` route {name}: used in 0 places; Pays for the cart."),
            format!("\nChosen: The route `{id}`: pub fn pay(cart: &Cart), at src/lib.rs:40; "),
        ] {
            assert!(answered.contains(&told), "{answered}");
        }
    }
}

/// The shop driven, whose cart has beside its type `useCart`, a function
/// that hands out a record: `total`, and `lines` with its `useAll`, which
/// another file has.
fn with_members() -> Told {
    let mut told = with_one("useCart", "function");
    let mut map = std::sync::Arc::unwrap_or_clone(told.map.take().unwrap());
    let free = map.functions.get_mut("shop::useCart").unwrap();
    let used = Use {
        file: "src/page.rs".to_owned(),
        line: 7,
        within: "page".to_owned(),
        declaration: false,
        function: None,
        module: "shop".to_owned(),
        node: Some("shop".to_owned()),
        test: false,
        writes: false,
    };
    let field = |name: &str, sig: &str, file: Option<&str>| Field {
        key: format!("shop::useCart.{name}"),
        name: name.to_owned(),
        sig: sig.to_owned(),
        file: file.map(str::to_owned),
        line: 3,
        doc: String::new(),
        uses: vec![used.clone()],
        to: Vec::new(),
    };
    free.fields = vec![
        field("total", "total: number", None),
        field("lines", "{ useAll }", Some("src/model.rs")),
    ];
    free.functions = vec![Function {
        key: "shop::useCart::lines.useAll".to_owned(),
        name: "lines.useAll".to_owned(),
        sig: "useAll: () => Line[]".to_owned(),
        file: "src/model.rs".to_owned(),
        line: 4,
        uses: vec![used.clone()],
        ..free.function.clone()
    }];
    told_as(map, &[])
}

#[tokio::test]
async fn the_members_a_function_hands_out_are_told_with_it_as_a_types_are() {
    let at = json!({ "at": ["shop::useCart"] });
    let (answered, _) = shown(at, with_members()).await;
    let answered = answered.unwrap();
    for told in [
        "\n`shop::useCart` function useCart: used in 0 places, 2 fields, 1 function; Pays",
        "\nCalled from: nowhere\nCalls: none\nUses fields: none\n\
         - field `total`: number; used in 1 place, written in 0\n\
         - field `lines`: { useAll }; used in 1 place, written in 0\n\
         - function `lines.useAll`: useAll: () => Line[]; called from 1 place, calls 0",
    ] {
        assert!(answered.contains(told), "{answered}");
    }
    // One that hands out none has no word of them.
    let (answered, _) = shown(json!({ "at": ["cart"] }), with_a_function()).await;
    let answered = answered.unwrap();
    assert!(answered.contains("used in 0 places; Pays"), "{answered}");
}

#[tokio::test]
async fn a_member_opens_its_card_and_is_told_after_it() {
    for (key, told) in [
        (
            "shop::useCart::lines.useAll",
            "\nThe function `shop::useCart::lines.useAll`: useAll: () => Line[], at \
             src/model.rs:4; Pays for the cart.\nCalled from: page at src/page.rs:7\n",
        ),
        (
            "shop::useCart.lines",
            "\nThe field `shop::useCart.lines`: { useAll }, at src/model.rs:3\n\
             Used from: page at src/page.rs:7",
        ),
        (
            "shop::useCart.total",
            "\nThe field `shop::useCart.total`: total: number, at src/lib.rs:3\n",
        ),
    ] {
        let (answered, asked) = shown(json!({ "at": [key] }), with_members()).await;
        assert_eq!(
            opened_at(&asked).unwrap().1,
            ["buyer", "shop", "cart", "shop::useCart", key]
        );
        let answered = answered.unwrap();
        assert!(answered.contains(told), "{answered}");
        assert!(
            answered.contains("\nChosen: The function `shop::useCart`: "),
            "{answered}"
        );
    }
    let (answered, _) = shown(json!({ "at": ["shop::useCart.none"] }), with_members()).await;
    let answered = answered.unwrap_err();
    assert!(
        answered.starts_with("the map has no node or function `shop::useCart.none`;"),
        "{answered}"
    );
}
