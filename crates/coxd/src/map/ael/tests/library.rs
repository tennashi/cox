//! A library, which the containers that link it hold: the shop with a
//! kit that its core and its printer driver both link, told as the
//! programs would answer of it.

use std::collections::BTreeMap;

use cox_map::generated::{Effect, Generated, Level, Line, NodeKind, Slice, Top};
use serde_json::{Value, json};

use super::{CHECKED, COLLECTED, INSPECTED};
use crate::contracts::refs::{Atlas, Ref};
use crate::map::ael::Shown;
use crate::map::ael::read::Bundle;

/// What `ael inspect` answers of the component `id`, inside `parent`,
/// or outside the project with none, which says `uses` of each of
/// `uses` and owns `owns`.
fn component(id: &str, parent: Option<&str>, uses: &[&str], owns: &[&str]) -> Value {
    let key = |id: &str| json!({ "kind": "component", "id": id });
    let mut title = id.replace('_', " ");
    title[..1].make_ascii_uppercase();
    let uses: Vec<Value> = (uses.iter())
        .map(|target| json!({ "target": key(target) }))
        .collect();
    json!({
        "entity": {
            "key": key(id),
            "title": title,
            "body": { "Component": {
                "parent": parent.map(key),
                "external": parent.is_none(),
                "uses": uses,
            } },
        },
        "impl_binding": { "owns": owns },
    })
}

/// What the programs answer of a shop with libraries.
pub(crate) struct Kitted {
    pub inspected: Value,
    pub collected: Value,
}

impl Kitted {
    /// The shop with a kit, a library under the shop: the slips of the
    /// core use it, and so does the spool, a component of the printer
    /// driver, and it reports to a ledger outside. With `parts`, the kit
    /// has two components inside it: the slips use its codes, the spool
    /// its paper, the codes the paper, and the paper reports.
    pub(crate) fn new(parts: bool) -> Self {
        let mut kitted = Self {
            inspected: serde_json::from_str(INSPECTED).unwrap(),
            collected: serde_json::from_str(COLLECTED).unwrap(),
        };
        let spool = ["apps/printer/src/spool/**"];
        kitted.add(component("ledger", None, &[], &[]));
        kitted.role("ledger", "external");
        kitted.role("kit", "library");
        if parts {
            kitted.add(component("kit", Some("shop"), &[], &["packages/kit/**"]));
            let codes = ["packages/kit/codes/**"];
            let paper = ["packages/kit/paper/**"];
            kitted.add(component("kit_codes", Some("kit"), &["kit_paper"], &codes));
            kitted.add(component("kit_paper", Some("kit"), &["ledger"], &paper));
            kitted.add(component(
                "spool",
                Some("printer_driver"),
                &["kit_paper"],
                &spool,
            ));
            kitted.uses("slips", "kit_codes");
        } else {
            kitted.add(component(
                "kit",
                Some("shop"),
                &["ledger"],
                &["packages/kit/**"],
            ));
            kitted.add(component("spool", Some("printer_driver"), &["kit"], &spool));
            kitted.uses("slips", "kit");
        }
        kitted
    }

    pub(crate) fn add(&mut self, component: Value) {
        let matches = self.inspected["matches"].as_array_mut().unwrap();
        matches.push(component);
    }

    /// The component `id`, as `ael inspect` answers it.
    fn said(&mut self, id: &str) -> &mut Value {
        let matches = self.inspected["matches"].as_array_mut().unwrap();
        let of = |found: &&mut Value| {
            let key = &found["entity"]["key"];
            key["kind"] == "component" && key["id"] == id
        };
        let found = matches.iter_mut().find(of).unwrap();
        &mut found["entity"]["body"]["Component"]
    }

    /// Has the component `id` say `uses` of `target`.
    pub(crate) fn uses(&mut self, id: &str, target: &str) {
        let uses = &mut self.said(id)["uses"];
        if uses.is_null() {
            *uses = json!([]);
        }
        let target = json!({ "target": { "kind": "component", "id": target } });
        uses.as_array_mut().unwrap().push(target);
    }

    /// Takes from the component `id` what it says it uses.
    fn uses_nothing(&mut self, id: &str) {
        self.said(id)["uses"] = json!([]);
    }

    pub(crate) fn role(&mut self, id: &str, role: &str) {
        let roles = self.collected["cox_bundle"]["c4_roles"]
            .as_array_mut()
            .unwrap();
        roles.push(json!({ "target": { "kind": "component", "id": id }, "role": role }));
    }

    pub(crate) fn bundle(&self) -> Bundle {
        let (inspected, collected) = (self.inspected.to_string(), self.collected.to_string());
        Bundle::of(&inspected, CHECKED, Some(&collected)).unwrap()
    }

    fn map(&self) -> Generated {
        crate::map::ael::map::generated(&self.bundle(), &[], &Shown::default())
    }
}

fn parts(level: &Level) -> Vec<&str> {
    level.parts.keys().map(String::as_str).collect()
}

/// The lines of `level`, each as its ends with `→` between them, or `↔`
/// when it is drawn both ways.
fn lines(lines: &[Line]) -> Vec<String> {
    let said = |line: &Line| {
        let arrow = if line.both { "↔" } else { "→" };
        format!("{} {arrow} {}", line.from, line.to)
    };
    lines.iter().map(said).collect()
}

#[test]
fn a_library_is_in_the_level_of_each_box_that_holds_it_and_not_in_the_systems() {
    let kitted = Kitted::new(false);
    assert_eq!(kitted.bundle().problems, Vec::<String>::new());
    let map = kitted.map();
    // The system's level shows its containers alone.
    assert_eq!(parts(&map.levels["shop"]), ["core", "printer_driver"]);
    assert_eq!(parts(&map.levels["core"]), ["kit", "orders", "slips"]);
    assert_eq!(parts(&map.levels["printer_driver"]), ["kit", "spool"]);
    // It is one box, with one node, and no level of boxes of its own.
    assert_eq!(map.nodes["kit"].kind, NodeKind::Part);
    assert_eq!(map.nodes["kit"].name, "Kit");
    assert_eq!(map.nodes["kit"].icon.as_deref(), Some("layers"));
    assert_eq!(map.nodes["kit"].owns, ["packages/kit"]);
    assert!(!map.levels.contains_key("kit") && map.shared.is_empty());
    // It sits after what uses it, as any component of the level.
    assert_eq!(map.levels["core"].parts["slips"], [380, 80]);
    assert_eq!(map.levels["core"].parts["kit"], [700, 80]);
    assert_eq!(map.levels["printer_driver"].parts["spool"], [60, 80]);
    assert_eq!(map.levels["printer_driver"].parts["kit"], [380, 80]);
}

#[test]
fn a_library_runs_where_its_holder_does_so_its_node_says_no_place() {
    let map = Kitted::new(true).map();
    // The slips are in the core, which is in the shop, which says where.
    assert_eq!(map.nodes["slips"].place.as_deref(), Some("device"));
    assert_eq!(map.nodes["spool"].place.as_deref(), Some("printer_box"));
    // The kit, and what is inside it, is in each of the two.
    assert_eq!(map.nodes["kit"].place, None);
    assert_eq!(map.nodes["kit_codes"].place, None);
    let places: Vec<&str> = map.places.keys().map(String::as_str).collect();
    assert_eq!(places, ["device", "floor", "kitchen", "printer_box"]);
}

#[test]
fn a_line_to_a_library_is_drawn_under_the_holder_whose_component_it_is_of() {
    let map = Kitted::new(false).map();
    assert_eq!(
        lines(&map.levels["core"].lines),
        [
            "handy ↔ orders",
            "kit → ledger",
            "orders → slips",
            "slips → printer_driver",
            "slips → kit",
        ]
    );
    // The slips' line is the core's own: the kit the driver holds has
    // none to the core. The driver keeps at its edge the lines none of
    // its components draws on.
    assert_eq!(
        lines(&map.levels["printer_driver"].lines),
        [
            "kit → ledger",
            "spool → kit",
            "printer_driver → printers",
            "core → printer_driver"
        ]
    );
}

#[test]
fn where_a_library_is_not_drawn_each_holder_stands_for_it_on_a_line_that_leaves_them() {
    let map = Kitted::new(false).map();
    // At the top the system stands for both, once.
    assert_eq!(
        lines(&map.top.lines),
        [
            "handy ↔ shop",
            "shop → printers",
            "shop → ledger",
            "staff → handy"
        ]
    );
    assert_eq!(map.top.right, ["ledger", "printers"]);
    // In the system's level the ledger is reached from each container
    // that links the kit, and no line says one container uses the other
    // for the kit they both hold.
    assert_eq!(
        lines(&map.levels["shop"].lines),
        [
            "handy ↔ core",
            "printer_driver → printers",
            "core → ledger",
            "printer_driver → ledger",
            "core → printer_driver",
        ]
    );
    assert_eq!(
        map.levels["shop"].lines[1].effect,
        Some(Effect::Irreversible)
    );
}

#[test]
fn a_library_with_components_inside_opens_on_them_once_for_each_holder() {
    let kitted = Kitted::new(true);
    assert_eq!(kitted.bundle().problems, Vec::<String>::new());
    let map = kitted.map();
    assert!(!map.levels.contains_key("kit"));
    let kit = &map.shared["kit"];
    assert_eq!(kit.keys().collect::<Vec<_>>(), ["core", "printer_driver"]);
    let (in_core, in_driver) = (&kit["core"], &kit["printer_driver"]);
    // The same boxes, each at the same place.
    assert_eq!(in_core.parts, in_driver.parts);
    assert_eq!(in_core.parts["kit_codes"], [60, 80]);
    assert_eq!(in_core.parts["kit_paper"], [380, 80]);
    assert_eq!(in_core.area, in_driver.area);
    // What is around them is the holder's level, moved aside, inside the
    // holder's edge and the shop's.
    let around = |level: &Level| -> Vec<String> { level.at.keys().cloned().collect() };
    assert_eq!(
        around(in_core),
        [
            "handy",
            "ledger",
            "orders",
            "printer_driver",
            "printers",
            "slips",
            "staff"
        ]
    );
    assert_eq!(
        around(in_driver),
        ["core", "handy", "ledger", "printers", "spool", "staff"]
    );
    assert_eq!(in_core.frames.keys().collect::<Vec<_>>(), ["core", "shop"]);
    assert_eq!(
        in_driver.frames.keys().collect::<Vec<_>>(),
        ["printer_driver", "shop"]
    );
    assert!(in_core.outer.is_empty() && in_driver.outer.is_empty());
    let [left, _, width, _] = in_core.area.unwrap();
    assert!(in_core.at["slips"][0] + 216 <= left);
    assert!(in_core.frames["core"][0] < in_core.at["slips"][0]);
    assert!(in_core.frames["core"][0] + in_core.frames["core"][2] >= left + width);
    // The lines of each are the holder's own, and those that leave it.
    assert_eq!(
        lines(&in_core.lines),
        [
            "kit_codes → kit_paper",
            "kit_paper → ledger",
            "slips → kit_codes"
        ]
    );
    assert_eq!(
        lines(&in_driver.lines),
        [
            "kit_codes → kit_paper",
            "kit_paper → ledger",
            "spool → kit_paper"
        ]
    );
    // Closed, the kit stands for what is inside it.
    assert_eq!(
        lines(&map.levels["printer_driver"].lines)[..2],
        ["kit → ledger", "spool → kit"]
    );
    assert_eq!(lines(&map.top.lines)[2], "shop → ledger");
}

#[test]
fn a_box_inside_a_library_opens_under_each_holder_with_the_librarys_level_around_it() {
    let mut kitted = Kitted::new(true);
    let sizes = ["packages/kit/paper/sizes/**"];
    kitted.add(component(
        "paper_sizes",
        Some("kit_paper"),
        &["ledger"],
        &sizes,
    ));
    let map = kitted.map();
    let paper = &map.shared["kit_paper"];
    assert_eq!(paper.keys().collect::<Vec<_>>(), ["core", "printer_driver"]);
    assert_eq!(parts(&paper["core"]), ["paper_sizes"]);
    assert_eq!(paper["core"].parts, paper["printer_driver"].parts);
    let frames =
        |holder: &str| -> Vec<&str> { paper[holder].frames.keys().map(String::as_str).collect() };
    assert_eq!(frames("core"), ["core", "kit", "shop"]);
    assert_eq!(frames("printer_driver"), ["kit", "printer_driver", "shop"]);
    assert!(paper["core"].at.contains_key("kit_codes"));
    assert!(paper["core"].at.contains_key("slips"));
    assert!(paper["printer_driver"].at.contains_key("spool"));
    assert!(!paper["printer_driver"].at.contains_key("slips"));
    assert!(!map.levels.contains_key("kit_paper"));
}

#[test]
fn a_library_no_box_holds_is_on_the_map_nowhere_which_is_told() {
    let mut kitted = Kitted::new(false);
    kitted.uses_nothing("slips");
    kitted.uses_nothing("spool");
    let bundle = kitted.bundle();
    assert_eq!(
        bundle.problems,
        [
            "the library `kit` is on the map nowhere: no component of a container says it \
             `uses` `kit`, or has another line to it. Have a component inside each container \
             that links it, of `core`, `printer_driver`, say `uses` of `kit`"
        ]
    );
    let map = crate::map::ael::map::generated(&bundle, &[], &Shown::default());
    let levels = map.levels.values();
    assert!(levels.clone().all(|level| !level.parts.contains_key("kit")));
    // Its line out is drawn from nothing.
    let all = levels.flat_map(|level| &level.lines).chain(&map.top.lines);
    assert!(
        all.clone().all(|line| line.to != "ledger"),
        "{:?}",
        lines(&map.top.lines)
    );
    assert!(map.nodes.contains_key("kit"));
}

#[test]
fn a_container_with_no_components_inside_it_holds_no_library() {
    let mut kitted = Kitted::new(false);
    // The printer driver is whole again, and says itself that it uses
    // the kit.
    let matches = kitted.inspected["matches"].as_array_mut().unwrap();
    matches.retain(|found| found["entity"]["key"]["id"] != "spool");
    kitted.uses("printer_driver", "kit");
    let bundle = kitted.bundle();
    assert_eq!(bundle.problems, Vec::<String>::new());
    let map = crate::map::ael::map::generated(&bundle, &[], &Shown::default());
    assert_eq!(parts(&map.levels["core"]), ["kit", "orders", "slips"]);
    assert!(!map.levels.contains_key("printer_driver"));
    // Nor is its line drawn from the core, which holds the kit.
    assert_eq!(
        lines(&map.levels["shop"].lines),
        [
            "handy ↔ core",
            "printer_driver → printers",
            "core → ledger",
            "core → printer_driver"
        ]
    );
}

#[test]
fn what_links_a_library_links_the_libraries_that_one_has_a_line_to() {
    let mut kitted = Kitted::new(false);
    // The kit uses the fonts, which nothing else does; the spool uses
    // the extras, which use the kit, and the slips do not.
    kitted.add(component("fonts", Some("shop"), &[], &[]));
    kitted.add(component("extras", Some("shop"), &["kit"], &[]));
    kitted.role("fonts", "library");
    kitted.role("extras", "library");
    kitted.uses("kit", "fonts");
    kitted.uses_nothing("spool");
    kitted.uses("spool", "extras");
    let bundle = kitted.bundle();
    assert_eq!(bundle.problems, Vec::<String>::new());
    let map = crate::map::ael::map::generated(&bundle, &[], &Shown::default());
    assert_eq!(
        parts(&map.levels["core"]),
        ["fonts", "kit", "orders", "slips"]
    );
    assert_eq!(
        parts(&map.levels["printer_driver"]),
        ["extras", "fonts", "kit", "spool"]
    );
    // A line between two libraries is drawn where both are.
    let core = lines(&map.levels["core"].lines);
    assert!(core.contains(&"kit → fonts".to_owned()), "{core:?}");
    assert!(core.iter().all(|line| !line.contains("extras")), "{core:?}");
    let driver = lines(&map.levels["printer_driver"].lines);
    assert_eq!(
        driver[..4],
        [
            "extras → kit",
            "kit → ledger",
            "kit → fonts",
            "spool → extras"
        ]
    );
    // And no container is drawn to use another for it.
    let shop = lines(&map.levels["shop"].lines);
    assert_eq!(shop.len(), 5, "{shop:?}");
}

#[test]
fn a_library_that_can_be_none_is_drawn_as_any_component_and_told() {
    let mut kitted = Kitted::new(true);
    kitted.role("kit_codes", "library");
    kitted.role("printers", "library");
    kitted.add(component("tools", None, &[], &["tools/**"]));
    kitted.said("tools")["external"] = json!(false);
    kitted.role("tools", "library");
    let bundle = kitted.bundle();
    assert_eq!(
        bundle.problems,
        [
            "the C4Role of `printers` is said twice: the first stands, so take one out",
            "`kit_codes` is said a library inside the library `kit`, so it is drawn as a \
             component of `kit`. Take the role from it, or say the `parent` of `kit` as its own",
            "`tools` is said a library and is inside no component, so it is drawn as a system \
             of its own. Say its `parent`, the system whose containers link it",
        ]
    );
    let map = crate::map::ael::map::generated(&bundle, &[], &Shown::default());
    assert_eq!(
        parts(&map.shared["kit"]["core"]),
        ["kit_codes", "kit_paper"]
    );
    assert!(map.top.right.contains(&"tools".to_owned()), "{:?}", map.top);
    // One that is external is a system outside.
    let mut kitted = Kitted::new(false);
    kitted.add(component("fonts", None, &[], &[]));
    kitted.role("fonts", "library");
    let bundle = kitted.bundle();
    assert_eq!(
        bundle.problems,
        [
            "`fonts` is said a library and external: a library is code of the project's own, \
             so it is drawn as a system outside. Give it the role `external`, or take \
             `external` from the component"
        ]
    );
    let map = crate::map::ael::map::generated(&bundle, &[], &Shown::default());
    assert_eq!(map.nodes["fonts"].kind, NodeKind::Outside);
}

#[test]
fn a_file_of_a_library_is_the_librarys_whoever_holds_it() {
    let files = [
        "packages/kit/codes/ean.ts",
        "packages/kit/index.ts",
        "apps/core/src/slips/queue.ts",
    ]
    .map(str::to_owned);
    let bundle = Kitted::new(true).bundle();
    let map = crate::map::ael::map::generated(&bundle, &files, &Shown::default());
    assert_eq!(map.files["packages/kit/codes/ean.ts"], "kit_codes");
    assert_eq!(map.files["packages/kit/index.ts"], "kit");
    assert_eq!(map.files["apps/core/src/slips/queue.ts"], "slips");
}

/// A slice of `map` for the staff, which does not reach the ledger, that
/// shows the levels `levels`, each with the parts given, and of the
/// kit's own level under each holder of `under` the parts given.
fn slice(map: &Generated, levels: &[(&str, &[&str])], under: &[(&str, &[&str])]) -> Slice {
    let level = |parts: &[&str]| Level {
        area: Some([0, 0, 0, 0]),
        size: None,
        outer: BTreeMap::new(),
        at: BTreeMap::new(),
        frames: BTreeMap::new(),
        parts: parts.iter().map(|id| ((*id).to_owned(), [0, 0])).collect(),
        lines: Vec::new(),
        entered: Vec::new(),
    };
    let kit = under
        .iter()
        .map(|(holder, parts)| ((*holder).to_owned(), level(parts)));
    let kit: BTreeMap<String, Level> = kit.collect();
    Slice {
        driver: "staff".to_owned(),
        top: Top {
            drivers: vec!["staff".to_owned()],
            right: vec!["printers".to_owned()],
            ..map.top.clone()
        },
        levels: (levels.iter())
            .map(|(id, parts)| ((*id).to_owned(), level(parts)))
            .collect(),
        shared: if kit.is_empty() {
            BTreeMap::new()
        } else {
            BTreeMap::from([("kit".to_owned(), kit)])
        },
        own: Vec::new(),
        ends: Vec::new(),
        boxes: 0,
        types: 0,
        functions: 0,
        outside: 0,
    }
}

#[test]
fn a_slice_shows_a_library_under_the_holder_it_comes_into_it_from_alone() {
    let bundle = Kitted::new(true).bundle();
    let map = crate::map::ael::map::generated(&bundle, &[], &Shown::default());
    // The staff's orders reach the kit's codes through the slips of the
    // core, and the printer driver through the slips too, where they do
    // not reach the kit.
    let mut placed = slice(
        &map,
        &[
            ("shop", &["core", "printer_driver"]),
            ("core", &["orders", "slips", "kit"]),
            ("printer_driver", &["spool"]),
        ],
        &[("core", &["kit_codes"])],
    );
    bundle.place(&mut placed);
    assert_eq!(parts(&placed.levels["core"]), ["kit", "orders", "slips"]);
    assert_eq!(
        placed.levels["core"].parts["kit"],
        map.levels["core"].parts["kit"]
    );
    assert_eq!(parts(&placed.levels["printer_driver"]), ["spool"]);
    // Of the driver's lines the slice has those the driver keeps at
    // its edge, and none of the kit's.
    assert_eq!(
        lines(&placed.levels["printer_driver"].lines),
        ["printer_driver → printers", "core → printer_driver"]
    );
    // The kit's level is placed as the map's is, of what the slice shows.
    let kit = &placed.shared["kit"];
    assert_eq!(kit.keys().collect::<Vec<_>>(), ["core"]);
    assert_eq!(parts(&kit["core"]), ["kit_codes"]);
    assert_eq!(lines(&kit["core"].lines), ["slips → kit_codes"]);
    assert_eq!(
        kit["core"].frames.keys().collect::<Vec<_>>(),
        ["core", "shop"]
    );
    assert!(kit["core"].at.contains_key("slips") && !kit["core"].at.contains_key("spool"));
    // The ledger, which the slice does not reach, is on none of its lines.
    assert_eq!(
        lines(&placed.levels["core"].lines),
        [
            "handy ↔ orders",
            "orders → slips",
            "slips → printer_driver",
            "slips → kit"
        ]
    );
}

#[test]
fn a_reference_to_a_library_and_into_one_opens_it_under_its_first_holder() {
    let kitted = Kitted::new(true);
    let shop = super::Shop::new();
    shop.answers("inspect.json", &kitted.inspected.to_string());
    shop.answers("collected.json", &kitted.collected.to_string());
    let atlas = Atlas::of(shop.root(), Some("ael"), Some("shop"), &shop.repository());
    let link = atlas.link(&Ref::Node("kit".to_owned()));
    assert_eq!(link.text, "Kit");
    assert_eq!(
        link.href.as_deref(),
        Some("cox://map/#shop%2Fael:shop/core/kit")
    );
    let inside = atlas.link(&Ref::Node("kit_paper".to_owned()));
    assert_eq!(
        inside.href.as_deref(),
        Some("cox://map/#shop%2Fael:shop/core/kit/kit_paper")
    );
    let reports = atlas.link(&Ref::Line(["kit_paper".to_owned(), "ledger".to_owned()]));
    assert_eq!(reports.text, "Kit paper → Ledger");
    assert!(!reports.missing);
    // A contract that names the kit as an actor reads.
    let mut kitted = kitted;
    let actors = &mut kitted.collected["cox_bundle"]["contracts"][0]["actors"];
    let kit = json!({ "comp": { "kind": "component", "id": "kit" } });
    actors.as_array_mut().unwrap().push(kit);
    let written = super::written(&kitted.bundle());
    let said = super::said(&written);
    let actor = |actor: &&Value| actor["id"] == "kit";
    let kit = said["model"]["actors"]
        .as_array()
        .unwrap()
        .iter()
        .find(actor);
    assert_eq!(kit.unwrap()["role"], "system");
}
