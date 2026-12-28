//! The types of the shop's map, from an index built here as an indexer
//! would write it, of files whose text the tests give.

use std::collections::BTreeMap;
use std::path::PathBuf;
use std::sync::Arc;

use cox_map::generated::Side;
use cox_map::generated::found::DriftKind;
use cox_map::generated::{Generated, Level, NodeKind, Type};
use cox_map::scip::{Document, Index, Occurrence, SymbolInformation, kind, role};
use prost::Message as _;
use serde_json::Value;

use super::super::tests::library::Kitted;
use super::super::tests::{Shop, bundle, program};
use super::{claims, typed};
use crate::map::ael::Shown;
use crate::map::indexers::{Indexer, Program};
use crate::map::{IndexState, Maps, Part, State, Told};
use crate::testing::{run_git, waits};

/// A file of the shop, and what an index says of it.
struct File {
    path: &'static str,
    text: &'static str,
    occurrences: Vec<Occurrence>,
    symbols: Vec<SymbolInformation>,
}

impl File {
    fn new(path: &'static str, text: &'static str) -> Self {
        Self {
            path,
            text,
            occurrences: Vec::new(),
            symbols: Vec::new(),
        }
    }

    /// The range of `name` on `line`.
    fn range(&self, line: usize, name: &str) -> Vec<i32> {
        let start = self.text.lines().nth(line).and_then(|text| text.find(name));
        let start = start.unwrap_or_else(|| panic!("no `{name}` on line {line} of {}", self.path));
        let at = |n: usize| i32::try_from(n).unwrap();
        vec![at(line), at(start), at(start + name.len())]
    }

    /// Defines `symbol`, a `kind`, named `name` on `line`, its definition
    /// spanning the lines `spans`.
    fn define(&mut self, symbol: &str, kind: i32, line: usize, name: &str, spans: (usize, usize)) {
        let at = |n: usize| i32::try_from(n).unwrap();
        self.occurrences.push(Occurrence {
            range: self.range(line, name),
            symbol: rust(symbol),
            symbol_roles: role::DEFINITION,
            enclosing_range: vec![at(spans.0), 0, at(spans.1), 1],
            ..Occurrence::default()
        });
        self.symbols.push(SymbolInformation {
            symbol: rust(symbol),
            kind,
            documentation: vec![format!("The {name}. More of it.")],
            ..SymbolInformation::default()
        });
    }

    fn refer(&mut self, symbol: &str, line: usize, name: &str) {
        self.occurrences.push(Occurrence {
            range: self.range(line, name),
            symbol: rust(symbol),
            ..Occurrence::default()
        });
    }

    fn document(self) -> Document {
        Document {
            relative_path: self.path.to_owned(),
            occurrences: self.occurrences,
            symbols: self.symbols,
            text: self.text.to_owned(),
            position_encoding: 1,
            ..Document::default()
        }
    }
}

/// A symbol of the Rust package `shop`, as rust-analyzer writes it.
fn rust(path: &str) -> String {
    format!("rust-analyzer cargo shop 0.1.0 {path}")
}

/// The files of the shop the index is of, each by its path from the
/// repository's folder: the orders' cart and its items, the entry, which
/// the core owns itself, holds a cart, and an item comes from, and the
/// printer's driver.
const FILES: [(&str, &str); 3] = [
    (
        "apps/core/src/orders/cart.rs",
        "/// Holds the items.\n\
         pub struct Cart {\n    \
             items: Vec<Item>,\n\
         }\n\
         pub struct Item {\n    \
             name: String,\n    \
             from: Entry,\n\
         }\n\
         impl Cart {\n    \
             pub fn add(&mut self, item: Item) {\n        \
                 item.rename();\n        \
                 self.items.push(item);\n    \
             }\n\
         }\n\
         impl Item {\n    \
             pub fn rename(&mut self) {}\n    \
             pub fn enter(&self) {\n        \
                 self.from.open();\n        \
                 self.from.cart;\n    \
             }\n\
         }\n",
    ),
    (
        "apps/core/src/entry.rs",
        "pub struct Entry {\n    \
             cart: Cart,\n\
         }\n\
         impl Entry {\n    \
             pub fn open(&self) {}\n\
         }\n",
    ),
    ("apps/printer/src/driver.rs", "pub struct Driver {}\n"),
];

/// The index an indexer would write of [`FILES`], with their text.
fn index() -> Index {
    let [cart, entry, driver] = FILES.map(|(path, text)| File::new(path, text));
    let (mut cart, mut entry, mut driver) = (cart, entry, driver);
    cart.define("orders/cart/Cart#", kind::STRUCT, 1, "Cart", (0, 3));
    cart.define("orders/cart/Cart#items.", kind::FIELD, 2, "items", (2, 2));
    cart.refer("orders/cart/Item#", 2, "Item");
    cart.define("orders/cart/Item#", kind::STRUCT, 4, "Item", (4, 7));
    cart.define("orders/cart/Item#name.", kind::FIELD, 5, "name", (5, 5));
    cart.define("orders/cart/Item#from.", kind::FIELD, 6, "from", (6, 6));
    cart.refer("entry/Entry#", 6, "Entry");
    cart.define(
        "orders/cart/impl#[Cart]add().",
        kind::METHOD,
        9,
        "add",
        (9, 12),
    );
    cart.refer("orders/cart/Item#", 9, "Item");
    cart.refer("orders/cart/impl#[Item]rename().", 10, "rename");
    cart.refer("orders/cart/Cart#items.", 11, "items");
    cart.define(
        "orders/cart/impl#[Item]rename().",
        kind::METHOD,
        15,
        "rename",
        (15, 15),
    );
    cart.define(
        "orders/cart/impl#[Item]enter().",
        kind::METHOD,
        16,
        "enter",
        (16, 19),
    );
    cart.refer("orders/cart/Item#from.", 17, "from");
    cart.refer("entry/impl#[Entry]open().", 17, "open");
    cart.refer("orders/cart/Item#from.", 18, "from");
    cart.refer("entry/Entry#cart.", 18, "cart");
    entry.define("entry/Entry#", kind::STRUCT, 0, "Entry", (0, 2));
    entry.define("entry/Entry#cart.", kind::FIELD, 1, "cart", (1, 1));
    entry.refer("orders/cart/Cart#", 1, "Cart");
    entry.define("entry/impl#[Entry]open().", kind::METHOD, 4, "open", (4, 4));
    driver.define("driver/Driver#", kind::STRUCT, 0, "Driver", (0, 0));
    let documents = [cart, entry, driver].into_iter().map(File::document);
    Index {
        documents: documents.collect(),
    }
}

/// The shop's map, of [`FILES`] and a file no component owns, with the
/// types of `index`.
fn shop(index: &Index) -> Generated {
    let mut files: Vec<String> = FILES.iter().map(|(path, _)| (*path).to_owned()).collect();
    files.push("README.md".to_owned());
    let map = super::super::map::generated(&bundle(), &files, &Shown::default());
    typed(&bundle(), &map, &files, "", index).unwrap()
}

#[test]
fn a_folder_is_one_claim_when_all_its_files_have_one_owner() {
    let claimed = |files: &[(&'static str, Option<&'static str>)]| {
        let mut claimed = BTreeMap::new();
        claims(files, 0, &mut claimed);
        claimed
    };
    let (core, orders) = (Some("core"), Some("orders"));
    // The files in the order of their paths, as they are claimed.
    let all = claimed(&[
        ("README.md", None),
        ("apps/core/src/entry.ts", core),
        ("apps/core/src/orders/deep/a.ts", orders),
        ("apps/core/src/orders/rules.ts", orders),
        ("apps/core/src/util/a.ts", core),
        ("apps/core/src/util/b.ts", core),
        ("apps/printer/notes.txt", None),
        ("apps/printer/src/driver.ts", Some("printer")),
        ("apps/printer/src/gen/x.ts", None),
    ]);
    assert_eq!(
        all,
        BTreeMap::from([
            ("core", vec!["apps/core/src/entry.ts", "apps/core/src/util"]),
            ("orders", vec!["apps/core/src/orders"]),
            ("printer", vec!["apps/printer/src/driver.ts"]),
        ])
    );
    // One owner of every file claims each folder at the top, not all of
    // it as one claim, which would name nothing.
    let whole = claimed(&[("a/x", core), ("b", core)]);
    assert_eq!(whole, BTreeMap::from([("core", vec!["a", "b"])]));
    // A folder and a file whose name starts as the folder's are apart.
    let near = claimed(&[("a.x", None), ("a/x", core), ("a0", orders)]);
    assert_eq!(
        near,
        BTreeMap::from([("core", vec!["a"]), ("orders", vec!["a0"])])
    );
    assert!(claimed(&[("a/x", None)]).is_empty());
}

#[test]
fn a_box_that_owns_code_opens_on_the_types_of_its_code() {
    let map = shop(&index());
    let types: Vec<(&str, &str)> = (map.types.values())
        .map(|ty| (ty.id.as_str(), ty.owner.as_str()))
        .collect();
    assert_eq!(
        types,
        [
            ("shop/driver/Driver", "printer_driver"),
            ("shop/entry/Entry", "core"),
            ("shop/orders/cart/Cart", "orders"),
            ("shop/orders/cart/Item", "orders"),
        ]
    );
    for (id, _) in &types {
        assert_eq!(map.nodes[*id].kind, NodeKind::Type);
    }
    // The orders, in the core's level, open on their types, with a line
    // where a field of one names the other.
    let orders = &map.levels["orders"];
    assert!(orders.size.is_some() && orders.area.is_none());
    assert_eq!(
        orders.parts.keys().collect::<Vec<_>>(),
        ["shop/orders/cart/Cart", "shop/orders/cart/Item"]
    );
    let line = |level: &str, from: &str, to: &str| {
        let lines = &map.levels[level].lines;
        lines.iter().any(|line| line.from == from && line.to == to)
    };
    assert!(line(
        "orders",
        "shop/orders/cart/Cart",
        "shop/orders/cart/Item"
    ));
    // A line of the level above that goes on to no type stays, to the
    // edge of the box opened.
    assert!(line("orders", "handy", "orders"));
    assert!(map.levels.contains_key("printer_driver"));
}

/// The nodes `ty` names beside itself: who owns it, where it and its
/// members are used from, and what its fields and its functions go to.
fn named(ty: &Type) -> Vec<&str> {
    let uses = (ty.fields.iter().map(|field| &field.uses))
        .chain(ty.functions.iter().map(|function| &function.uses))
        .chain([&ty.uses]);
    let from = uses.flatten().filter_map(|used| used.node.as_deref());
    let to = ty.fields.iter().flat_map(|field| &field.to);
    let calls = ty.functions.iter().flat_map(|function| &function.calls);
    let on = calls.filter_map(|call| call.node.as_deref());
    let named = from.chain(to.map(String::as_str)).chain(on);
    named.chain([ty.owner.as_str()]).collect()
}

#[test]
fn the_levels_hold_the_components_and_the_types_and_no_other_box() {
    let map = shop(&index());
    let bundle = bundle();
    let known = |id: &str| bundle.components.contains_key(id) || map.types.contains_key(id);
    for (opens, level) in &map.levels {
        assert!(known(opens), "{opens}");
        for part in level.parts.keys() {
            assert!(known(part), "{part} in {opens}");
        }
        for line in &level.lines {
            assert!(known(&line.from) && known(&line.to), "{line:?} in {opens}");
        }
    }
    for id in map.nodes.keys() {
        assert!(known(id), "{id}");
    }
    for ty in map.types.values() {
        for node in named(ty) {
            assert!(known(node), "{node} in {}", ty.id);
        }
    }
    // The core and the shop open on the components inside them alone.
    let parts = |level: &str| -> Vec<&str> {
        let parts = map.levels[level].parts.keys();
        parts.map(String::as_str).collect()
    };
    assert_eq!(parts("core"), ["orders", "slips"]);
    assert_eq!(parts("shop"), bundle.inside("shop").collect::<Vec<_>>());
}

#[test]
fn a_type_of_what_a_box_with_boxes_inside_owns_is_in_no_level_and_found_from_those_that_use_it() {
    let map = shop(&index());
    let entry = "shop/entry/Entry";
    assert_eq!(map.types[entry].owner, "core");
    assert_eq!(map.nodes[entry].kind, NodeKind::Type);
    let placed = map
        .levels
        .values()
        .any(|level| level.parts.contains_key(entry));
    assert!(!placed);

    // An item of the orders comes from it, calls it and reads its field:
    // each names it as a type of the map, or the core that owns it.
    let item = map.detail("shop/orders/cart/Item").unwrap();
    let from = map.types["shop/orders/cart/Item"]
        .fields
        .iter()
        .find(|field| field.name == "from");
    assert_eq!(from.unwrap().to, ["core"]);
    let enter = item
        .card
        .functions()
        .iter()
        .find(|function| function.name == "enter");
    let calls: Vec<(&str, Option<&str>, Option<&str>)> = (enter.unwrap().calls.iter())
        .map(|call| {
            (
                call.name.as_str(),
                call.key.as_deref(),
                call.node.as_deref(),
            )
        })
        .filter(|(_, _, node)| *node == Some(entry))
        .collect();
    assert_eq!(
        calls,
        [
            ("Entry::open", Some("shop/entry/Entry::open"), Some(entry)),
            ("Entry.cart", Some("shop/entry/Entry.cart"), Some(entry)),
        ]
    );
    assert_eq!(item.to["shop/entry/Entry.cart"], ["orders"]);

    // Its own detail answers, and says who uses it.
    let detail = map.detail(entry).unwrap();
    let open = &detail.card.functions()[0];
    assert_eq!(open.name, "open");
    let by = &open.uses[0];
    assert_eq!(by.function.as_deref(), Some("shop/orders/cart/Item::enter"));
    assert_eq!(by.node.as_deref(), Some("shop/orders/cart/Item"));
    let cart = &map.types["shop/orders/cart/Cart"];
    let held = cart.uses.iter().find(|used| used.within == "Entry.cart");
    assert_eq!(held.unwrap().node.as_deref(), Some("core"));
}

#[test]
fn a_function_of_no_type_is_owned_and_placed_as_a_type_is() {
    // The orders open one by a function of theirs, which calls one that
    // the core owns itself, beside the boxes inside it.
    let mut open = File::new(
        "apps/core/src/orders/open.rs",
        "pub fn open() {\n    greet();\n}\n",
    );
    open.define("orders/open/open().", kind::FUNCTION, 0, "open", (0, 2));
    open.refer("greet/greet().", 1, "greet");
    let mut greet = File::new(
        "apps/core/src/greet.rs",
        "pub fn greet(item: &Item) {\n    item.enter();\n}\n",
    );
    greet.define("greet/greet().", kind::FUNCTION, 0, "greet", (0, 2));
    greet.refer("orders/cart/Item#", 0, "Item");
    greet.refer("orders/cart/impl#[Item]enter().", 1, "enter");
    let added = [open.path, greet.path];
    let mut index = index();
    let documents = [open, greet].into_iter().map(File::document);
    index.documents.extend(documents);
    let files = FILES.iter().map(|(path, _)| *path).chain(added);
    let files: Vec<String> = files.map(str::to_owned).collect();
    let told = super::super::map::generated(&bundle(), &files, &Shown::default());
    let map = typed(&bundle(), &told, &files, "", &index).unwrap();

    let (open, greet) = ("shop/orders/open::open", "shop/greet::greet");
    assert_eq!(map.functions[open].owner, "orders");
    assert!(map.levels["orders"].parts.contains_key(open));
    assert_eq!(map.functions[greet].owner, "core");
    let mut levels = map.levels.values();
    assert!(!levels.any(|level| level.parts.contains_key(greet)));
    // Each is found from the other, and from the type it calls.
    let node = |detail: &str| -> Vec<Option<String>> {
        let function = &map.functions[detail].function;
        let from = function.uses.iter().map(|used| used.node.clone());
        let to = function.calls.iter().map(|call| call.node.clone());
        from.chain(to).collect()
    };
    let item = "shop/orders/cart/Item";
    assert_eq!(node(open), [Some(greet.to_owned())]);
    assert_eq!(node(greet), [Some(open.to_owned()), Some(item.to_owned())]);
    let uses = &map.types[item].uses;
    assert!(uses.iter().any(|used| used.node.as_deref() == Some(greet)));
}

#[test]
fn a_type_of_a_box_in_no_level_with_none_inside_it_is_in_no_level() {
    let files: Vec<String> = FILES.iter().map(|(path, _)| (*path).to_owned()).collect();
    let mut bundle = bundle();
    bundle.components.get_mut("printer_driver").unwrap().parent = None;
    let told = super::super::map::generated(&bundle, &files, &Shown::default());
    let map = typed(&bundle, &told, &files, "", &index()).unwrap();
    assert_eq!(map.types["shop/driver/Driver"].owner, "printer_driver");
    assert!(map.nodes.contains_key("shop/driver/Driver"));
    assert!(!map.levels.contains_key("printer_driver"));
    let placed = |level: &Level| level.parts.contains_key("shop/driver/Driver");
    assert!(!map.levels.values().any(placed));
}

#[test]
fn code_the_module_leaves_out_has_no_types_on_the_map() {
    let files: Vec<String> = FILES.iter().map(|(path, _)| (*path).to_owned()).collect();
    let mut bundle = bundle();
    bundle.ignore = vec!["apps/core/src/orders/**".to_owned()];
    let told = super::super::map::generated(&bundle, &files, &Shown::default());
    assert_eq!(told.files.get("apps/core/src/orders/cart.rs"), None);
    let map = typed(&bundle, &told, &files, "", &index()).unwrap();
    let types: Vec<&str> = map.types.values().map(|ty| ty.id.as_str()).collect();
    assert_eq!(types, ["shop/driver/Driver", "shop/entry/Entry"]);
    assert!(!map.levels.contains_key("orders"));
}

#[test]
fn the_map_stays_as_the_ael_folder_tells_it_but_for_the_types() {
    let files: Vec<String> = FILES.iter().map(|(path, _)| (*path).to_owned()).collect();
    let told = super::super::map::generated(&bundle(), &files, &Shown::default());
    let map = shop(&index());
    assert_eq!(map.top, told.top);
    assert_eq!(map.files, told.files);
    // Who writes a state is as told, with the drivers that reach it.
    let mut states = map.states.clone();
    for writer in states.iter_mut().flat_map(|state| &mut state.writers) {
        writer.drivers.clear();
    }
    assert_eq!(states, told.states);
    for (id, level) in &told.levels {
        assert_eq!(&map.levels[id], level, "{id}");
    }
    for (id, node) in &told.nodes {
        assert_eq!(&map.nodes[id], node, "{id}");
    }
    // The drift is what `ael check` found, then where the code is not
    // laid out as `.ael/` tells: the core owns its entry itself, a
    // module beside those of the components inside it.
    assert_ne!(told.drift, []);
    assert!(told.drift.iter().all(|drift| drift.kind == DriftKind::Spec));
    let (checked, laid) = map.drift.split_at(told.drift.len());
    assert_eq!(checked, told.drift);
    let laid: Vec<&str> = laid.iter().map(|drift| drift.id.as_str()).collect();
    assert_eq!(laid, ["unmapped-submodule:core"]);
    // A system and a person around the shop, and a component that owns
    // no code the index has, open on nothing.
    for leaf in ["handy", "staff", "printers", "slips"] {
        assert!(!map.levels.contains_key(leaf), "{leaf}");
    }
}

#[test]
fn a_map_with_no_index_of_its_code_has_no_types() {
    let files: Vec<String> = FILES.iter().map(|(path, _)| (*path).to_owned()).collect();
    let told = super::super::map::generated(&bundle(), &files, &Shown::default());
    let none = Index {
        documents: Vec::new(),
    };
    let slices_alone = |mut map: Generated| {
        map.slices.clear();
        for writer in map.states.iter_mut().flat_map(|state| &mut state.writers) {
            writer.drivers.clear();
        }
        map
    };
    assert_eq!(
        slices_alone(typed(&bundle(), &told, &files, "", &none).unwrap()),
        told
    );
    // Nor has one whose boxes own no file.
    let bare = super::super::map::generated(&bundle(), &[], &Shown::default());
    assert_eq!(
        slices_alone(typed(&bundle(), &bare, &[], "", &index()).unwrap()),
        bare
    );
}

/// The shop with a technician, a system around it that uses the
/// printer's driver alone.
fn shop_with_a_technician() -> crate::map::ael::read::Bundle {
    let mut bundle = bundle();
    let mut technician = bundle.components["handy"].clone();
    technician.title = "Technician".to_owned();
    technician.uses = vec![("printer_driver".to_owned(), Vec::new())];
    technician.implements.clear();
    technician.consumes.clear();
    technician.owns.clear();
    let components = &mut bundle.components;
    components.insert("technician".to_owned(), technician);
    bundle
}

/// What the slice of `driver` shows: the nodes around its top, and the
/// parts of each of its levels.
fn shown(map: &Generated, driver: &str) -> (Vec<String>, Vec<(String, Vec<String>)>) {
    let slice = map.slices.iter().find(|slice| slice.driver == driver);
    let slice = slice.unwrap_or_else(|| panic!("no slice of {driver}"));
    let around = slice.top.left.iter().chain(&slice.top.right);
    let levels = slice.levels.iter().map(|(id, level)| {
        let parts = level.parts.keys().cloned().collect();
        (id.clone(), parts)
    });
    (around.cloned().collect(), levels.collect())
}

fn level(id: &str, parts: &[&str]) -> (String, Vec<String>) {
    let parts = parts.iter().map(|part| (*part).to_owned());
    (id.to_owned(), parts.collect())
}

#[test]
fn each_driver_has_a_slice_of_what_its_lines_and_the_code_lead_to() {
    let files: Vec<String> = FILES.iter().map(|(path, _)| (*path).to_owned()).collect();
    let told = super::super::map::generated(&shop_with_a_technician(), &files, &Shown::default());
    assert_eq!(told.top.drivers, ["staff", "technician"]);
    let map = typed(&shop_with_a_technician(), &told, &files, "", &index()).unwrap();
    assert_eq!(map.top, told.top);
    let drivers: Vec<&str> = (map.slices.iter())
        .map(|slice| slice.driver.as_str())
        .collect();
    assert_eq!(drivers, ["staff", "technician"]);

    // The technician sets the printer's driver working, and what that
    // reaches: none of the core.
    let (around, levels) = shown(&map, "technician");
    assert_eq!(around, ["technician", "printers"]);
    assert_eq!(
        levels,
        [
            level("printer_driver", &["shop/driver/Driver"]),
            level("shop", &["printer_driver"]),
        ]
    );
    let technician = &map.slices[1];
    assert_eq!(technician.types, 1);
    assert_eq!(technician.own, [] as [&str; 0]);

    // The staff set all of the shop working, through the handy.
    let (around, levels) = shown(&map, "staff");
    assert_eq!(around, ["staff", "handy", "printers"]);
    assert_eq!(
        levels,
        [
            level("core", &["orders", "slips"]),
            level(
                "orders",
                &["shop/orders/cart/Cart", "shop/orders/cart/Item"]
            ),
            level("printer_driver", &["shop/driver/Driver"]),
            level("shop", &["core", "printer_driver"]),
        ]
    );
    // A slice's levels of components are placed as the map's are, of
    // what it shows, and the people stand in the rows of the systems
    // they use. A level inside another keeps around it what the slice
    // shows of the level above, and no more.
    let staff = &map.slices[0];
    let core = &staff.levels["core"];
    assert_eq!(core.parts, map.levels["core"].parts);
    assert_eq!(core.lines, map.levels["core"].lines);
    let around: Vec<&str> = core.at.keys().map(String::as_str).collect();
    assert_eq!(around, ["handy", "printer_driver", "printers", "staff"]);
    assert!(map.levels["core"].at.contains_key("technician"));
    assert_eq!(core.frames.keys().collect::<Vec<_>>(), ["shop"]);
    assert_eq!(
        staff.top.rows,
        BTreeMap::from([("handy".to_owned(), 0), ("staff".to_owned(), 0)])
    );
    let shop = &staff.levels["shop"];
    assert_eq!(shop.outer["staff"], shop.outer["handy"]);
    assert!(!shop.outer.contains_key("technician"));
    // The technician's one box of the shop sits where a level's first
    // does, in a box no larger than it needs, with the lines it has left.
    let shop = &technician.levels["shop"];
    assert_eq!(shop.parts["printer_driver"], [60, 80]);
    assert!(shop.area.unwrap()[2] < map.levels["shop"].area.unwrap()[2]);
    let outer: Vec<(&str, Side)> = (shop.outer.iter())
        .map(|(id, at)| (id.as_str(), at.0))
        .collect();
    assert_eq!(
        outer,
        [("printers", Side::Right), ("technician", Side::Left)]
    );
    let lines: Vec<(&str, &str)> = (shop.lines.iter())
        .map(|line| (line.from.as_str(), line.to.as_str()))
        .collect();
    assert_eq!(
        lines,
        [
            ("printer_driver", "printers"),
            ("technician", "printer_driver")
        ]
    );

    // No slice places what stands for a box's own code.
    let placed = (map.slices.iter())
        .flat_map(|slice| slice.levels.values())
        .flat_map(|level| level.parts.keys().chain(level.outer.keys()));
    assert!(placed.into_iter().all(|id| !id.contains(':')));

    // Who writes a state is told with the drivers whose slices show it.
    assert_eq!(map.states[0].writers[0].node, "orders");
    assert_eq!(map.states[0].writers[0].drivers, ["staff"]);
}

#[test]
fn a_slice_keeps_its_driver_s_line_to_the_box_opened() {
    // An auditor uses the core, as is said of the core itself.
    let mut bundle = bundle();
    let mut auditor = bundle.components["handy"].clone();
    auditor.title = "Auditor".to_owned();
    auditor.uses = vec![("core".to_owned(), Vec::new())];
    auditor.implements.clear();
    auditor.consumes.clear();
    auditor.owns.clear();
    bundle.components.insert("auditor".to_owned(), auditor);
    let files: Vec<String> = FILES.iter().map(|(path, _)| (*path).to_owned()).collect();
    let told = super::super::map::generated(&bundle, &files, &Shown::default());
    let map = typed(&bundle, &told, &files, "", &index()).unwrap();
    let kept = |level: &Level| {
        let mut lines = level.lines.iter();
        lines.any(|line| line.from == "auditor" && line.to == "core")
    };
    assert!(kept(&map.levels["core"]));
    let slice = |driver: &str| {
        let mut slices = map.slices.iter();
        slices.find(|slice| slice.driver == driver).unwrap()
    };
    assert!(kept(&slice("auditor").levels["core"]));
    // The staff's slice does not show the auditor.
    assert!(!kept(&slice("staff").levels["core"]));
    // The code is read against the boxes as before.
    let plain = shop(&index());
    assert_eq!(
        map.types.keys().collect::<Vec<_>>(),
        plain.types.keys().collect::<Vec<_>>()
    );
}

#[test]
fn a_system_of_ours_that_calls_the_shop_is_no_driver() {
    let mut bundle = shop_with_a_technician();
    bundle.components.get_mut("technician").unwrap().external = false;
    let files: Vec<String> = FILES.iter().map(|(path, _)| (*path).to_owned()).collect();
    let told = super::super::map::generated(&bundle, &files, &Shown::default());
    assert_eq!(told.top.drivers, ["staff"]);
    assert_eq!(told.top.left, ["staff", "handy", "technician"]);
    let map = typed(&bundle, &told, &files, "", &index()).unwrap();
    assert_eq!(map.slices.len(), 1);
    assert_eq!(map.types.len(), 4);
}

#[test]
fn a_map_with_no_index_of_its_code_has_the_slices_its_lines_give() {
    let none = Index {
        documents: Vec::new(),
    };
    for files in [
        FILES.iter().map(|(path, _)| (*path).to_owned()).collect(),
        Vec::new(),
    ] {
        let told =
            super::super::map::generated(&shop_with_a_technician(), &files, &Shown::default());
        let map = typed(&shop_with_a_technician(), &told, &files, "", &none).unwrap();
        assert!(map.types.is_empty());
        let (around, levels) = shown(&map, "technician");
        assert_eq!(around, ["technician", "printers"]);
        assert_eq!(levels, [level("shop", &["printer_driver"])]);
        let (around, levels) = shown(&map, "staff");
        assert_eq!(around, ["staff", "handy", "printers"]);
        assert_eq!(
            levels,
            [
                level("core", &["orders", "slips"]),
                level("shop", &["core", "printer_driver"]),
            ]
        );
        assert_eq!(map.slices[1].types, 0);
    }
}

#[test]
fn a_map_whose_boxes_do_not_hold_together_says_why() {
    let files: Vec<String> = FILES.iter().map(|(path, _)| (*path).to_owned()).collect();
    let why = |component: &str, parent: &str| {
        let mut bundle = bundle();
        bundle.components.get_mut(component).unwrap().parent = Some(parent.to_owned());
        let told = super::super::map::generated(&bundle, &files, &Shown::default());
        typed(&bundle, &told, &files, "", &index()).unwrap_err()
    };
    // A component that is its own parent, and two that are each other's.
    assert_eq!(
        why("orders", "orders"),
        "levels.orders.parts: `orders` is inside itself"
    );
    assert_eq!(
        why("core", "orders"),
        "levels.core: `core` is inside itself; levels.orders: `orders` is inside itself"
    );
}

/// The shop with [`FILES`] committed, as a crate of Rust, and maps whose
/// indexer writes [`index`] of it, once it is let.
struct Indexed {
    shop: Shop,
    maps: Maps,
    /// While this file is there, the indexer waits.
    gate: PathBuf,
    /// While this file is there, the indexer fails.
    fail: PathBuf,
}

impl Indexed {
    fn new() -> Self {
        let shop = Shop::new();
        shop.write("Cargo.toml", "[package]\nname = \"shop\"\n");
        for (file, text) in FILES {
            shop.write(file, text);
        }
        run_git(&shop.repository(), &["add", "-A"]).unwrap();
        run_git(&shop.repository(), &["commit", "-qm", "the code"]).unwrap();
        let kept = shop.root().join("kept");
        std::fs::create_dir_all(kept.join("scratch")).unwrap();
        let (gate, fail) = (kept.join("gate"), kept.join("fail"));
        std::fs::write(kept.join("index.scip"), index().encode_to_vec()).unwrap();
        let script = format!(
            "#!/bin/sh\n\
             if [ \"$1\" = --version ]; then echo 'fake 1.0'; exit 0; fi\n\
             while [ -f '{gate}' ]; do sleep 0.02; done\n\
             if [ -f '{fail}' ]; then echo 'the shop is closed' >&2; exit 3; fi\n\
             cp '{index}' \"$1\"\n",
            gate = gate.display(),
            fail = fail.display(),
            index = kept.join("index.scip").display(),
        );
        program(&kept.join("fake-indexer"), &script);
        let maps = Self::maps_with(&shop, kept.join("fake-indexer").display().to_string());
        Self {
            shop,
            maps,
            gate,
            fail,
        }
    }

    /// Maps of `shop` whose indexer of Rust is the program at `path`.
    fn maps_with(shop: &Shop, path: String) -> Maps {
        let kept = shop.root().join("kept");
        let indexer = Indexer {
            name: "fake".to_owned(),
            language: "Rust".to_owned(),
            markers: vec!["Cargo.toml".to_owned()],
            unless: Vec::new(),
            members: None,
            program: Program::Path(path),
            args: vec!["{out}".to_owned()],
            config: None,
            needs: Vec::new(),
            borrows: None,
        };
        Maps::new(
            kept.join("cache"),
            Some(kept.join("scratch")),
            vec![indexer],
        )
    }

    /// The shop's map, as it is told now.
    fn told(&self) -> Told {
        self.maps.told(self.shop.root(), Some("shop/ael"), false)
    }

    /// The shop's map, as soon as no index of it is being made.
    fn settled(&self) -> Told {
        let mut told = None;
        waits::until("the index is made", || {
            let now = self.told();
            let settled = now.state != State::Indexing;
            told = Some(now);
            settled
        });
        told.unwrap()
    }
}

/// What the C4 map of the shop has whatever its index: its levels, of
/// the components inside each, and what `ael check` found, which no
/// index is waited for to tell.
fn assert_told_as_the_ael_folder_tells(told: &Told) {
    assert!(told.whole);
    let map = told.map.as_ref().unwrap();
    assert_eq!(map.top.center, "shop");
    let parts: Vec<&String> = map.levels["core"].parts.keys().collect();
    assert_eq!(parts, ["orders", "slips"]);
    assert!(map.levels["shop"].parts.contains_key("printer_driver"));
    assert!(map.drift.iter().any(|drift| drift.kind == DriftKind::Spec));
    assert_eq!(told.problems, [] as [&str; 0]);
    // Nor are its drivers and their slices, which the lines alone give.
    assert_eq!(map.top.drivers, ["staff"]);
    let drivers: Vec<&str> = (map.slices.iter())
        .map(|slice| slice.driver.as_str())
        .collect();
    assert_eq!(drivers, ["staff"]);
}

#[test]
fn the_types_of_an_ael_repository_fill_in_once_its_code_is_indexed() {
    let indexed = Indexed::new();
    std::fs::write(&indexed.gate, "").unwrap();
    let before = indexed.told();
    assert_eq!(before.state, State::Indexing);
    assert_eq!(before.indexes.len(), 1);
    assert_eq!(before.indexes[0].directory, "directories/shop");
    assert_eq!(before.indexes[0].language.as_deref(), Some("Rust"));
    assert!(matches!(
        before.indexes[0].state,
        IndexState::Indexing { .. }
    ));
    assert_eq!(before.indexes[0].drawn, None);
    assert_told_as_the_ael_folder_tells(&before);
    assert!(before.map.as_ref().unwrap().types.is_empty());

    std::fs::remove_file(&indexed.gate).unwrap();
    let told = indexed.settled();
    assert_eq!(told.state, State::Ready);
    assert_eq!(told.indexes[0].state, IndexState::Ready);
    assert_eq!(told.indexes[0].drawn, told.indexes[0].commit);
    assert_told_as_the_ael_folder_tells(&told);
    assert_ne!(told.tag, before.tag);
    let (map, c4) = (told.map.as_ref().unwrap(), before.map.as_ref().unwrap());
    // The drift is what the check found, as before, then what the
    // index shows of how the code is laid out.
    assert!(c4.drift.iter().all(|drift| drift.kind == DriftKind::Spec));
    assert_eq!(map.drift[..c4.drift.len()], c4.drift);
    let laid: Vec<&str> = (map.drift[c4.drift.len()..].iter())
        .map(|drift| drift.id.as_str())
        .collect();
    assert_eq!(laid, ["unmapped-submodule:core"]);
    for (id, level) in &c4.levels {
        assert_eq!(&map.levels[id], level, "{id}");
    }
    let cart = &map.types["shop/orders/cart/Cart"];
    assert_eq!(cart.owner, "orders");
    assert_eq!(cart.file, "directories/shop/apps/core/src/orders/cart.rs");
    assert_eq!(map.types["shop/entry/Entry"].owner, "core");
    let lines = &map.levels["orders"].lines;
    let between = |line: &&cox_map::generated::Line| {
        line.from == "shop/orders/cart/Cart" && line.to == "shop/orders/cart/Item"
    };
    assert!(lines.iter().any(|line| between(&line)), "{lines:?}");

    // A page is told the heads of the types with the map, and the detail
    // of one as it asks.
    let outline: Value = serde_json::from_str(&told.json(&Part::default())).unwrap();
    assert_eq!(outline["state"], "ready");
    assert_eq!(outline["whole"], true);
    let head = &outline["map"]["types"]["shop/orders/cart/Cart"];
    assert_eq!(head["box"], "orders");
    assert_eq!(head["line"], 2);
    assert!(head.get("fields").is_none());
    assert_eq!(
        outline["map"]["nodes"]["shop/orders/cart/Cart"]["kind"],
        "type"
    );
    // A type of what the core owns itself is told as the core's, and no
    // box but the components is told, or opens.
    assert_eq!(outline["map"]["types"]["shop/entry/Entry"]["box"], "core");
    assert_eq!(outline["map"]["nodes"]["shop/entry/Entry"]["kind"], "type");
    for told in ["levels", "nodes"] {
        let ids = outline["map"][told].as_object().unwrap().keys();
        let other: Vec<&String> = ids.filter(|id| id.contains(':')).collect();
        assert_eq!(other, [] as [&String; 0], "{told}");
    }
    let levels = outline["map"]["levels"].as_object().unwrap();
    let placed = |level: &Value| level["parts"].get("shop/entry/Entry").is_some();
    assert!(!levels.values().any(placed));
    let part = Part::Type("shop/orders/cart/Cart".to_owned());
    let detail: Value = serde_json::from_str(&told.json(&part)).unwrap();
    assert_eq!(detail["tag"].as_str(), told.tag.as_deref());
    assert_eq!(detail["type"]["fields"][0]["name"], "items");
    assert_eq!(
        detail["type"]["fields"][0]["to"][0],
        "shop/orders/cart/Item"
    );
    let add = &detail["type"]["functions"][0];
    assert_eq!(add["name"], "add");
    let calls: Vec<(&str, &str)> = (add["calls"].as_array().unwrap().iter())
        .map(|call| {
            (
                call["kind"].as_str().unwrap(),
                call["name"].as_str().unwrap(),
            )
        })
        .collect();
    assert_eq!(
        calls,
        [("function", "Item::rename"), ("field", "Cart.items")]
    );
    // Who names it is told too: the entry's field, in what the core owns
    // itself.
    let named = &detail["type"]["uses"][0];
    assert_eq!(named["in"], "Entry.cart");
    assert_eq!(named["node"], "core");
    let part = Part::Type("shop/entry/Entry".to_owned());
    let detail: Value = serde_json::from_str(&told.json(&part)).unwrap();
    assert_eq!(detail["type"]["box"], "core");

    // Asked again, the map is the one drawn, not drawn again.
    let again = indexed.told();
    assert!(Arc::ptr_eq(again.map.as_ref().unwrap(), map));
    assert_eq!(again.tag, told.tag);
}

#[test]
fn what_changed_in_a_file_falls_on_its_types_and_on_the_boxes_around_them() {
    let indexed = Indexed::new();
    indexed.settled();
    indexed.shop.write(FILES[0].0, "pub struct Cart {}\n");
    let changed = indexed.settled().changed;
    let on: Vec<&str> = changed.keys().map(String::as_str).collect();
    assert_eq!(
        on,
        [
            "core",
            "orders",
            "shop",
            "shop/orders/cart/Cart",
            "shop/orders/cart/Item"
        ]
    );
    assert_eq!(changed["shop/orders/cart/Cart"].files, 1);
    // What the core owns itself falls on its type, and on the core.
    indexed.shop.write(FILES[1].0, "pub struct Entry {}\n");
    let changed = indexed.settled().changed;
    assert_eq!(changed["shop/entry/Entry"].files, 1);
    assert_eq!(changed["core"].files, 2);
    assert_eq!(changed["shop"].files, 2);
}

#[test]
fn a_map_whose_index_is_not_made_is_told_as_the_ael_folder_tells_it() {
    // The indexer fails.
    let indexed = Indexed::new();
    std::fs::write(&indexed.fail, "").unwrap();
    let told = indexed.settled();
    assert_eq!(told.state, State::Incomplete);
    let IndexState::Failed { reason } = &told.indexes[0].state else {
        panic!("{:?}", told.indexes);
    };
    assert!(reason.contains("the shop is closed"), "{reason}");
    assert_told_as_the_ael_folder_tells(&told);
    assert!(told.map.as_ref().unwrap().types.is_empty());

    // The indexer is not there.
    let missing = Indexed::maps_with(&indexed.shop, "/no/such/indexer".to_owned());
    let told = missing.told(indexed.shop.root(), Some("shop/ael"), false);
    assert_eq!(told.state, State::Incomplete);
    assert!(
        matches!(told.indexes[0].state, IndexState::Missing { .. }),
        "{:?}",
        told.indexes
    );
    assert_told_as_the_ael_folder_tells(&told);

    // Once it is made, the types are there.
    std::fs::remove_file(&indexed.fail).unwrap();
    let again = indexed
        .maps
        .told(indexed.shop.root(), Some("shop/ael"), true);
    assert_eq!(again.state, State::Indexing);
    assert_eq!(indexed.settled().map.unwrap().types.len(), 4);
}

#[test]
fn a_repository_whose_components_own_no_file_has_no_index_made() {
    let indexed = Indexed::new();
    for file in ["apps", "Cargo.toml"] {
        run_git(&indexed.shop.repository(), &["rm", "-rq", file]).unwrap();
    }
    let told = indexed.told();
    assert_eq!(told.state, State::Ready);
    assert_eq!(told.indexes, []);
    assert!(told.map.unwrap().levels.contains_key("core"));
}

/// The spool's reel, which holds a paper of the kit.
const REEL: (&str, &str) = (
    "apps/printer/src/spool/reel.rs",
    "pub struct Reel {\n    paper: Paper,\n}\n",
);

/// [`index`] with [`REEL`], and with the kit's paper in the file
/// `paper`.
fn index_with_a_kit(paper: &'static str) -> Index {
    let mut paper = File::new(paper, "pub struct Paper {}\n");
    let mut reel = File::new(REEL.0, REEL.1);
    paper.define("kit/Paper#", kind::STRUCT, 0, "Paper", (0, 0));
    reel.define("spool/Reel#", kind::STRUCT, 0, "Reel", (0, 2));
    reel.define("spool/Reel#paper.", kind::FIELD, 1, "paper", (1, 1));
    reel.refer("kit/Paper#", 1, "Paper");
    let mut index = index();
    let documents = [paper, reel].into_iter().map(|file| Document {
        relative_path: file.path.to_owned(),
        occurrences: file.occurrences,
        symbols: file.symbols,
        text: file.text.to_owned(),
        position_encoding: 1,
        ..Document::default()
    });
    index.documents.extend(documents);
    index
}

/// The parts of each level of `shared`, by the box, then by its holder.
fn held(shared: &BTreeMap<String, BTreeMap<String, Level>>) -> Vec<(&str, &str, Vec<&str>)> {
    let levels = shared.iter().flat_map(|(id, under)| {
        under.iter().map(move |(holder, level)| {
            let parts = level.parts.keys().map(String::as_str).collect();
            (id.as_str(), holder.as_str(), parts)
        })
    });
    levels.collect()
}

#[test]
fn a_box_inside_a_library_opens_on_the_same_types_under_each_holder() {
    let bundle = Kitted::new(true).bundle();
    let paper = "packages/kit/paper/sheet.rs";
    let mut files: Vec<String> = FILES.iter().map(|(path, _)| (*path).to_owned()).collect();
    files.extend([paper.to_owned(), REEL.0.to_owned()]);
    let map = super::super::map::generated(&bundle, &files, &Shown::default());
    let typed = typed(&bundle, &map, &files, "", &index_with_a_kit(paper)).unwrap();

    // The paper is found once, and is the kit's paper's.
    let ty = &typed.types["shop/kit/Paper"];
    assert_eq!(ty.owner, "kit_paper");
    assert_eq!(
        held(&typed.shared),
        [
            ("kit", "core", vec!["kit_codes", "kit_paper"]),
            ("kit", "printer_driver", vec!["kit_codes", "kit_paper"]),
            ("kit_paper", "core", vec!["shop/kit/Paper"]),
            ("kit_paper", "printer_driver", vec!["shop/kit/Paper"]),
        ]
    );
    for id in ["kit", "kit_codes", "kit_paper"] {
        assert!(!typed.levels.contains_key(id), "{id}");
    }
    // Each is wired to what is around it under its holder: the spool,
    // of the printer's driver, has its line to the paper there alone.
    let from_the_spool = |holder: &str| {
        let lines = typed.shared["kit_paper"][holder].lines.iter();
        lines.filter(|line| line.from == "spool").count()
    };
    assert_eq!(from_the_spool("printer_driver"), 1);
    assert_eq!(from_the_spool("core"), 0);

    // The staff's slice comes into the kit from the core and from the
    // printer's driver, and shows it under both.
    let staff = &typed.slices[0];
    assert_eq!(staff.driver, "staff");
    assert_eq!(held(&staff.shared), held(&typed.shared));
    assert!(staff.levels["core"].parts.contains_key("kit"));
    assert!(!staff.levels.contains_key("kit"));
}

#[test]
fn the_types_of_a_library_fill_in_under_each_box_that_holds_it() {
    let indexed = Indexed::new();
    let kitted = Kitted::new(false);
    let shop = &indexed.shop;
    shop.answers("inspect.json", &kitted.inspected.to_string());
    shop.answers("collected.json", &kitted.collected.to_string());
    let paper = "packages/kit/paper.rs";
    shop.write(paper, "pub struct Paper {}\n");
    shop.write(REEL.0, REEL.1);
    run_git(&shop.repository(), &["add", "-A"]).unwrap();
    run_git(&shop.repository(), &["commit", "-qm", "the kit"]).unwrap();
    let index = index_with_a_kit(paper).encode_to_vec();
    std::fs::write(shop.root().join("kept/index.scip"), index).unwrap();

    let told = indexed.settled();
    assert_eq!(told.state, State::Ready, "{:?}", told.indexes);
    assert_eq!(told.problems, [] as [&str; 0]);
    let map = told.map.as_ref().unwrap();
    // The kit is a part of each holder's level, and of no other: its
    // own level is of its types, once under each.
    for holder in ["core", "printer_driver"] {
        assert!(map.levels[holder].parts.contains_key("kit"), "{holder}");
    }
    assert!(!map.levels["shop"].parts.contains_key("kit"));
    assert!(!map.levels.contains_key("kit"));
    assert_eq!(
        held(&map.shared),
        [
            ("kit", "core", vec!["shop/kit/Paper"]),
            ("kit", "printer_driver", vec!["shop/kit/Paper"]),
        ]
    );
    assert_eq!(map.types["shop/kit/Paper"].owner, "kit");
    let staff = &map.slices[0];
    assert_eq!(held(&staff.shared), held(&map.shared));
    // As the page reads it.
    let json = serde_json::to_value(map).unwrap();
    assert!(json["shared"]["kit"]["printer_driver"]["parts"]["shop/kit/Paper"].is_array());
    assert!(json["slices"][0]["shared"]["kit"]["core"].is_object());
}
