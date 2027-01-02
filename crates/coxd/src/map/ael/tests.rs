//! An AEL repository read and drawn: `testdata/shop` is one, and the
//! three `.json` files beside it are what `ael` 0.3.0 and `kcl` 0.13.3
//! answered of it. The tests read them with programs that answer the
//! same; [`the_real_programs_read_the_shop`] runs the real ones, when it
//! is told where they are.

use std::path::{Path, PathBuf};

use cox_map::generated::found::DriftKind;
use cox_map::generated::{Effect, Outer, Side};
use cox_map::generated::{Generated, NodeKind};
use serde_json::{Value, json};

use super::contract::Written;
use super::placement::Placement;
use super::read::{self, Bundle};
use super::tools::{self, Tools};
use super::workspace::{Shown, Workspace};
use crate::contracts::refs::{Atlas, Ref};
use crate::testing::{TempDir, run_git, untouched};

const INSPECTED: &str = include_str!("testdata/inspect.json");
const CHECKED: &str = include_str!("testdata/check.json");
const COLLECTED: &str = include_str!("testdata/collected.json");
const MODULE: &str = include_str!("testdata/shop/.ael/kcl.mod");

/// The shop as its repository reads: what the programs answered of it,
/// and what its module leaves out.
pub(super) fn bundle() -> Bundle {
    let mut bundle = Bundle::of(INSPECTED, CHECKED, Some(COLLECTED)).unwrap();
    bundle.ignore = read::run::ignored(MODULE);
    bundle
}

/// What `kcl` answered of the shop's `.cox/`, which says no module of its
/// parts, with what it collects changed by `change`.
fn packaged_with(change: impl FnOnce(&mut Value)) -> String {
    let mut collected: Value = serde_json::from_str(COLLECTED).unwrap();
    let inserted = &mut collected["cox_bundle"];
    for role in inserted["c4_roles"].as_array_mut().unwrap() {
        role.as_object_mut().unwrap().remove("quint_module");
    }
    change(inserted);
    collected.to_string()
}

/// The shop as [`Shop::packaged`] reads.
fn packaged_bundle() -> Bundle {
    let collected = packaged_with(|_| ());
    let mut bundle = Bundle::of(INSPECTED, CHECKED, Some(&collected)).unwrap();
    bundle.ignore = read::run::ignored(MODULE);
    bundle.packaged = true;
    bundle
}

/// The bundle of the shop with what it collects changed by `change`.
fn bundle_with(change: impl FnOnce(&mut Value)) -> Bundle {
    let mut collected: Value = serde_json::from_str(COLLECTED).unwrap();
    change(&mut collected["cox_bundle"]);
    Bundle::of(INSPECTED, CHECKED, Some(&collected.to_string())).unwrap()
}

/// What `ael inspect` answered of the shop, with each of its components
/// changed by `change`, which is given its id and what is said of it.
pub(crate) fn inspected_with(change: impl Fn(&str, &mut Value)) -> String {
    let mut inspected: Value = serde_json::from_str(INSPECTED).unwrap();
    for found in inspected["matches"].as_array_mut().unwrap() {
        let key = found["entity"]["key"].clone();
        if key["kind"] == "component" {
            change(key["id"].as_str().unwrap(), found);
        }
    }
    inspected.to_string()
}

/// What the paths of the repository `shop`, which keeps its own
/// specification, start with from its project's folder.
fn in_the_shop() -> Shown {
    let checkout = Workspace::beside(Path::new("/project/directories/shop"));
    checkout.shown(Path::new("/project")).unwrap()
}

fn written(bundle: &Bundle) -> Written {
    let mut all = super::contract::written(bundle);
    assert_eq!(all.len(), 1);
    all.remove(0).unwrap()
}

fn said(written: &Written) -> Value {
    serde_json::from_str(&written.text).unwrap()
}

fn copy(from: &Path, to: &Path) {
    std::fs::create_dir_all(to).unwrap();
    for entry in std::fs::read_dir(from).unwrap() {
        let entry = entry.unwrap();
        let to = to.join(entry.file_name());
        if entry.file_type().unwrap().is_dir() {
            copy(&entry.path(), &to);
        } else {
            std::fs::copy(entry.path(), to).unwrap();
        }
    }
}

pub(super) fn program(file: &Path, script: &str) {
    crate::testing::program(file);
    std::fs::write(file, script).unwrap();
}

/// What stands for `kcl`: of a `.cox/`, it tells where the package is
/// once it "fetched" it, and collects with the module Cox gives it; of
/// an `.ael/`, it collects with the schemas there.
const KCL: &str = r#"#!/bin/sh
echo "kcl $* (lock $KCL_PKG_PATH)" >> {log}
touch kcl.mod.lock
case "$*" in
"mod metadata --update")
    grep -q 'tennashi/cox' kcl.mod || exit 3
    at="$KCL_PKG_PATH/cox_kcl-cox-v0.7.0/kcl/cox"
    mkdir -p "$at"
    echo "cloning 'https://github.com/tennashi/cox' with tag 'kcl-cox-v0.7.0'"
    echo "{\"packages\":{\"cox\":{\"name\":\"cox\",\"manifest_path\":\"$at\"}}}"
    ;;
*)
    if test -f order.k || test -f c4.k; then
        grep -q cox_collect kcl.mod && grep -q '^import cox$' _cox_collect.k || exit 3
        echo "cloning 'https://github.com/tennashi/cox' with tag 'kcl-cox-v0.7.0'"
    else
        test -f ext/cox.k && test -f kcl.mod && test -f _cox_collect.k && test -d .gen || exit 3
    fi
    cat {bin}/collected.json
    ;;
esac
"#;

/// Programs in `root` that answer as `ael` and `kcl` did of the shop,
/// writing each run in a log there, which this thread reads with from
/// now on.
pub(crate) fn programs(root: &Path) {
    let tools = Tools {
        ael: root.join("bin/ael"),
        kcl: Some(root.join("bin/kcl")),
        kcl_home: Some(root.join("kcl-home")),
    };
    let (bin, log) = (root.join("bin"), root.join("log"));
    std::fs::create_dir_all(&bin).unwrap();
    for (file, text) in [
        ("inspect.json", INSPECTED),
        ("check.json", CHECKED),
        ("collected.json", COLLECTED),
    ] {
        std::fs::write(bin.join(file), text).unwrap();
    }
    // As the real one: it reads the repository it is given whole,
    // from the folder it runs in, generates what the module depends
    // on, and ends badly when its check found something.
    let ael = format!(
        "#!/bin/sh\necho \"ael $*\" >> {log}\ncase \"$3\" in\n/*) ;;\n*) echo \"resolving root \
         $3\" >&2; exit 2 ;;\nesac\nmkdir -p \"$3/.ael/.gen\"\ncase \"$*\" in\n\
         *inspect*) cat {bin}/inspect.json ;;\n*check*) cat {bin}/check.json; exit 1 ;;\nesac\n",
        log = log.display(),
        bin = bin.display(),
    );
    // As the real one: it writes a lock where it runs, finds what
    // the files import from where it runs alone, and says what it
    // fetches before it answers.
    let kcl = KCL
        .replace("{log}", &log.display().to_string())
        .replace("{bin}", &bin.display().to_string());
    program(&tools.ael, &ael);
    program(&bin.join("kcl"), &kcl);
    tools::on_this_thread(Some(tools));
}

/// A project with the shop as its repository `shop`, and programs that
/// answer as `ael` and `kcl` did of it, writing each run in a log.
pub(crate) struct Shop {
    folder: TempDir,
}

impl Shop {
    pub(crate) fn new() -> Self {
        Self::kept(Placement::Repository)
    }

    /// The shop whose project keeps its specification: `.ael/` and the
    /// folder of its contract are in the project's folder, and the
    /// repository has its code alone.
    pub(crate) fn apart() -> Self {
        Self::kept(Placement::Project)
    }

    fn kept(placement: Placement) -> Self {
        let folder = TempDir::new();
        programs(folder.path());
        let shop = Self { folder };
        let testdata = Path::new(env!("CARGO_MANIFEST_DIR")).join("src/map/ael/testdata");
        copy(&testdata.join("shop"), &shop.repository());
        if placement == Placement::Project {
            placement.keep(shop.root()).unwrap();
            let spec = shop.root().join("ael/shop");
            std::fs::create_dir_all(&spec).unwrap();
            for part in [".ael", "specs"] {
                std::fs::rename(shop.repository().join(part), spec.join(part)).unwrap();
            }
        }
        run_git(&shop.repository(), &["init", "-q"]).unwrap();
        run_git(&shop.repository(), &["add", "-A"]).unwrap();
        run_git(&shop.repository(), &["commit", "-qm", "the shop"]).unwrap();
        shop
    }

    /// The shop that says what Cox inserts in its `.cox/` too, as a
    /// package that depends on Cox's own.
    fn packaged() -> Self {
        let shop = Self::new();
        let testdata = Path::new(env!("CARGO_MANIFEST_DIR")).join("src/map/ael/testdata");
        copy(&testdata.join("cox"), &shop.repository().join(".cox"));
        shop.answers("collected.json", &packaged_with(|_| ()));
        run_git(&shop.repository(), &["add", "-A"]).unwrap();
        run_git(&shop.repository(), &["commit", "-qm", "the package"]).unwrap();
        shop
    }

    pub(crate) fn root(&self) -> &Path {
        self.folder.path()
    }

    /// The project's folder, for a test that keeps files of its own in
    /// it.
    pub(crate) fn into_folder(self) -> TempDir {
        self.folder
    }

    pub(crate) fn repository(&self) -> PathBuf {
        self.root().join("directories/shop")
    }

    /// The specification of the shop, as the project finds it.
    pub(crate) fn ael(&self) -> Workspace {
        let project = crate::contracts::named::Project::of(self.root());
        let of_shop =
            |place: &&crate::contracts::named::Kept| place.repository.as_deref() == Some("shop");
        project.places.iter().find(of_shop).unwrap().ael.clone()
    }

    /// What a program answers from now on.
    pub(crate) fn answers(&self, file: &str, text: &str) {
        std::fs::write(self.root().join("bin").join(file), text).unwrap();
    }

    /// Writes `file` of the specification's folder.
    pub(crate) fn specify(&self, file: &str, text: &str) {
        let file = self.ael().spec().join(file);
        std::fs::create_dir_all(file.parent().unwrap()).unwrap();
        std::fs::write(file, text).unwrap();
    }

    /// A worktree of the shop that Cox made, on a branch of its name.
    pub(crate) fn worktree(&self, name: &str) -> PathBuf {
        let worktree = self.root().join("worktrees/shop").join(name);
        std::fs::create_dir_all(worktree.parent().unwrap()).unwrap();
        let at = worktree.to_str().unwrap();
        let add = ["worktree", "add", "-q", "-b", name, at];
        run_git(&self.repository(), &add).unwrap();
        worktree
    }

    /// The folders `ael` was run on so far, in order.
    fn roots(&self) -> Vec<PathBuf> {
        let runs = self.runs();
        let of_ael = runs.iter().filter_map(|run| {
            let rest = run.strip_prefix("ael --no-daemon --root ")?;
            Some(PathBuf::from(rest.split(' ').next()?))
        });
        of_ael.collect()
    }

    pub(crate) fn write(&self, file: &str, text: &str) {
        let file = self.repository().join(file);
        std::fs::create_dir_all(file.parent().unwrap()).unwrap();
        std::fs::write(file, text).unwrap();
    }

    /// The runs of the programs so far, a line each.
    fn runs(&self) -> Vec<String> {
        let log = std::fs::read_to_string(self.root().join("log")).unwrap_or_default();
        log.lines().map(str::to_owned).collect()
    }

    pub(super) fn maps(&self) -> crate::map::Maps {
        let kept = self.root().join("kept");
        crate::map::Maps::new(kept.join("cache"), None, Vec::new())
    }
}

mod apart;
pub(crate) mod library;
mod words;

#[test]
fn the_entities_and_what_cox_inserts_are_read_together() {
    let bundle = bundle();
    assert_eq!(
        bundle.components.keys().collect::<Vec<_>>(),
        [
            "core",
            "handy",
            "orders",
            "printer_driver",
            "printers",
            "shop",
            "slips",
            "staff"
        ]
    );
    let orders = &bundle.components["orders"];
    assert_eq!(orders.parent.as_deref(), Some("core"));
    assert_eq!(orders.owns, ["apps/core/src/orders/**"]);
    assert_eq!(orders.implements, ["handy_api"]);
    assert!(bundle.components["handy"].external);
    assert_eq!(bundle.interfaces["handy_api"], "Handy to shop boundary");
    assert_eq!(bundle.states["orders::accepted"].component, "orders");
    assert_eq!(
        bundle.operations["orders::place_order"].writes,
        ["orders::accepted"]
    );
    let slip = &bundle.invariants["slip_printed_once"];
    assert_eq!(slip.gaps.len(), 1);
    assert!(
        slip.gaps[0].starts_with("No test covers a printer"),
        "{:?}",
        slip.gaps
    );
    assert_eq!(bundle.roles.len(), 6);
    assert_eq!(bundle.boundaries["handy_api"].to_comp.id, "orders");
    assert_eq!(bundle.contracts[0].id, "order");
    assert_eq!(bundle.checks.len(), 2);
    assert_eq!(bundle.held[0].held_on, "2026-12-22");
    assert_eq!(bundle.diagnostics[0].rule, "pin/needs-update");
    assert_eq!(bundle.problems, [] as [&str; 0]);
    assert_eq!(
        bundle.outwards("orders").collect::<Vec<_>>(),
        ["orders", "core", "shop"]
    );
}

#[test]
fn a_repository_that_inserts_nothing_reads_as_its_entities_alone() {
    let bundle = Bundle::of(INSPECTED, CHECKED, None).unwrap();
    assert_eq!(bundle.components.len(), 8);
    assert!(bundle.roles.is_empty() && bundle.contracts.is_empty());
}

#[test]
fn an_answer_that_does_not_read_says_which_program_gave_it() {
    let why = Bundle::of("{", CHECKED, None).unwrap_err();
    assert!(why[0].contains("ael inspect --all --json"), "{why:?}");
    let why = Bundle::of(INSPECTED, CHECKED, Some("{\"other\": 1}")).unwrap_err();
    assert!(why[0].contains("kcl run"), "{why:?}");
}

#[test]
fn every_reference_of_what_cox_inserts_is_to_an_entity() {
    let key = |kind: &str, id: &str| json!({ "kind": kind, "id": id });
    let bundle = bundle_with(|inserted| {
        inserted["c4_roles"][0]["target"] = key("component", "kitchen");
        inserted["boundaries"][0]["target"] = key("interface", "fax");
        inserted["boundaries"][0]["from_comp"] = key("component", "pager");
        inserted["boundaries"][0]["to_comp"] = key("component", "tray");
        inserted["contracts"][0]["requirement"] = key("requirement", "be_quick");
        inserted["contracts"][0]["actors"][0]["comp"] = key("component", "cook");
        inserted["contracts"][0]["boundaries"][1] = key("interface", "telex");
        inserted["contracts"][0]["unverified"][0]["invariant"] = key("invariant", "no_fire");
        inserted["checks"][0]["target"] = key("invariant", "no_flood");
        inserted["checks"][1]["contract"] = json!("refund");
        inserted["held"][0]["target"] = key("decision", "paper_only");
    });
    let named = |what: &str| {
        let found = bundle.problems.iter().any(|problem| problem.contains(what));
        assert!(found, "no problem names {what}: {:#?}", bundle.problems);
    };
    for what in [
        "the C4Role of `kitchen` names `component.kitchen` as its target",
        "the BoundaryProfile of `fax` names `interface.fax` as its target",
        "names `component.pager` as its from_comp",
        "names `component.tray` as its to_comp",
        "the QuintContract `order` names `requirement.be_quick` as its requirement",
        "names `component.cook` as its actors[].comp",
        "names `interface.telex` as its boundaries[]",
        "names `invariant.no_fire` as its unverified[].invariant",
        "the QuintCheck of `no_flood` names `invariant.no_flood` as its target",
        "names the contract `refund`, and no QuintContract has that id: there are order",
        "the Held of `paper_only` names `decision.paper_only` as its target",
    ] {
        named(what);
    }
    assert_eq!(bundle.problems.len(), 11, "{:#?}", bundle.problems);
}

#[test]
fn what_is_said_twice_and_evidence_of_nothing_a_boundary_has_are_problems() {
    let bundle = bundle_with(|inserted| {
        let again = inserted["c4_roles"][0].clone();
        inserted["c4_roles"].as_array_mut().unwrap().push(again);
        let again = inserted["contracts"][0].clone();
        inserted["contracts"].as_array_mut().unwrap().push(again);
        let grounds = inserted["boundaries"][0]["evidence"]["direction"].clone();
        inserted["boundaries"][0]["evidence"]["speed"] = grounds;
    });
    assert_eq!(bundle.roles.len(), 6);
    assert_eq!(bundle.contracts.len(), 1);
    assert_eq!(bundle.problems.len(), 3, "{:#?}", bundle.problems);
    assert!(
        bundle
            .problems
            .iter()
            .any(|problem| problem.contains("evidence of `speed`"))
    );
}

#[test]
fn the_top_is_the_c4_context_with_who_starts_left_and_what_is_reached_right() {
    let map = super::map::generated(&bundle(), &[], &Shown::default());
    assert_eq!(map.top.center, "shop");
    assert_eq!(map.top.left, ["staff", "handy"]);
    assert_eq!(map.top.right, ["printers"]);
    // The staff start the shop working, through the handy: a system
    // someone is behind is what they use, and no driver.
    assert_eq!(map.top.drivers, ["staff"]);
    assert!(map.slices.is_empty() && map.types.is_empty());
    let lines: Vec<(&str, &str, bool, Option<Effect>)> = (map.top.lines.iter())
        .map(|line| (line.from.as_str(), line.to.as_str(), line.both, line.effect))
        .collect();
    // A boundary to a container deep inside is the system's at the top.
    assert_eq!(
        lines,
        [
            ("handy", "shop", true, None),
            ("shop", "printers", false, Some(Effect::Irreversible)),
            ("staff", "handy", false, None),
        ]
    );
}

#[test]
fn each_component_with_components_inside_is_a_level_placed_as_its_lines_flow() {
    let map = super::map::generated(&bundle(), &[], &Shown::default());
    assert_eq!(map.levels.keys().collect::<Vec<_>>(), ["core", "shop"]);
    let shop = &map.levels["shop"];
    assert_eq!(shop.area, Some([0, 0, 700, 220]));
    assert_eq!(shop.parts["core"], [60, 80]);
    assert_eq!(shop.parts["printer_driver"], [380, 80]);
    // The staff, a person, stand in the row of the handy they use.
    assert_eq!(shop.outer["staff"], Outer(Side::Left, 80));
    assert_eq!(shop.outer["handy"], Outer(Side::Left, 80));
    assert_eq!(shop.outer["printers"], Outer(Side::Right, 80));
    let ends = |level: &str| -> Vec<(String, String)> {
        let lines = map.levels[level].lines.iter();
        lines
            .map(|line| (line.from.clone(), line.to.clone()))
            .collect()
    };
    let pair = |from: &str, to: &str| (from.to_owned(), to.to_owned());
    // What is inside the core stands as the core where the core is closed.
    assert_eq!(
        ends("shop"),
        [
            pair("handy", "core"),
            pair("printer_driver", "printers"),
            pair("core", "printer_driver")
        ]
    );
    let core = &map.levels["core"];
    // All that the shop's level shows stays around the core, whether a
    // line of the core's reaches it or not, moved aside as the core
    // grows from its card, inside the shop's edge.
    let around: Vec<&str> = core.at.keys().map(String::as_str).collect();
    assert_eq!(around, ["handy", "printer_driver", "printers", "staff"]);
    assert!(core.outer.is_empty());
    assert_eq!(core.frames.keys().collect::<Vec<_>>(), ["shop"]);
    let [left, top, width, height] = core.area.unwrap();
    let [edge_left, edge_top, edge_width, edge_height] = core.frames["shop"];
    assert!(edge_left < left && edge_top < top);
    assert!(edge_left + edge_width > core.at["printer_driver"][0] + 216);
    assert!(edge_top + edge_height > top + height);
    // The driver of the printers was right of the core, and is right
    // of its box; the handy and the staff left of the shop, the staff,
    // a person, furthest; the printers right of it.
    assert!(core.at["printer_driver"][0] >= left + width);
    assert!(core.at["handy"][0] + 248 <= edge_left);
    assert!(core.at["staff"][0] + 248 <= core.at["handy"][0]);
    assert!(core.at["printers"][0] >= edge_left + edge_width);
    assert_eq!(core.parts["orders"], [60, 80]);
    assert_eq!(core.parts["slips"], [380, 80]);
    // A line that leaves the level goes to what is drawn beside it.
    assert_eq!(
        ends("core"),
        [
            pair("handy", "orders"),
            pair("orders", "slips"),
            pair("slips", "printer_driver")
        ]
    );
    assert!(core.lines[0].both);
    assert_eq!(shop.lines[1].effect, Some(Effect::Irreversible));
}

#[test]
fn a_box_opened_keeps_at_its_edge_the_lines_none_of_its_parts_draws_on() {
    // The staff use the core and the core uses the printers, as is said
    // of the core itself and of nothing inside it.
    let uses = |target: &str| json!({ "target": { "kind": "component", "id": target } });
    let inspected = inspected_with(|id, found| {
        let component = &mut found["entity"]["body"]["Component"];
        match id {
            "staff" => component["uses"].as_array_mut().unwrap().push(uses("core")),
            "core" => component["uses"] = json!([uses("printers")]),
            _ => {}
        }
    });
    let bundle = Bundle::of(&inspected, CHECKED, Some(COLLECTED)).unwrap();
    let map = super::map::generated(&bundle, &[], &Shown::default());
    let ends = |level: &str| -> Vec<(&str, &str)> {
        let lines = map.levels[level].lines.iter();
        lines
            .map(|line| (line.from.as_str(), line.to.as_str()))
            .collect()
    };
    assert!(ends("shop").contains(&("staff", "core")));
    assert!(ends("shop").contains(&("core", "printers")));
    // The handy's line goes on to the orders, and the core's to the
    // printer's driver starts at the slips: neither stays at the edge.
    assert_eq!(
        ends("core"),
        [
            ("handy", "orders"),
            ("orders", "slips"),
            ("slips", "printer_driver"),
            ("core", "printers"),
            ("staff", "core"),
        ]
    );
    // The parts are placed as the lines between them flow, whatever
    // the box keeps.
    let plain = super::map::generated(&self::bundle(), &[], &Shown::default());
    assert_eq!(map.levels["core"].parts, plain.levels["core"].parts);
    assert_eq!(map.levels["core"].area, plain.levels["core"].area);
}

#[test]
fn a_box_in_no_level_has_beside_it_what_the_lines_it_keeps_reach() {
    // The core is a system of its own, which the staff use, as is said
    // of the core itself.
    let uses = |target: &str| json!({ "target": { "kind": "component", "id": target } });
    let inspected = inspected_with(|id, found| {
        let component = found["entity"]["body"]["Component"].as_object_mut();
        let component = component.unwrap();
        match id {
            "staff" => component["uses"].as_array_mut().unwrap().push(uses("core")),
            "core" => drop(component.remove("parent")),
            _ => {}
        }
    });
    let bundle = Bundle::of(&inspected, CHECKED, Some(COLLECTED)).unwrap();
    let map = super::map::generated(&bundle, &[], &Shown::default());
    assert_eq!(map.top.center, "shop");
    let core = &map.levels["core"];
    assert!(core.at.is_empty());
    assert_eq!(core.outer["staff"].0, Side::Left);
    let kept = core.lines.iter().find(|line| line.to == "core").unwrap();
    assert_eq!(kept.from, "staff");
}

#[test]
fn a_component_that_crosses_an_interface_whose_boundary_is_between_others_has_its_own_line() {
    // The boundary of the handy's interface starts at the staff, so the
    // handy's own use of the orders through it is told by no boundary.
    let bundle = bundle_with(|inserted| {
        inserted["boundaries"][0]["from_comp"]["id"] = json!("staff");
    });
    let map = super::map::generated(&bundle, &[], &Shown::default());
    let lines: Vec<(&str, &str, bool)> = (map.levels["shop"].lines.iter())
        .map(|line| (line.from.as_str(), line.to.as_str(), line.both))
        .collect();
    assert!(lines.contains(&("staff", "core", true)), "{lines:?}");
    assert!(lines.contains(&("handy", "core", false)), "{lines:?}");
}

#[test]
fn two_components_that_use_each_other_have_a_mutual_line_and_a_request_with_its_answer_none() {
    let inspected = inspected_with(|id, found| {
        if id == "slips" {
            found["entity"]["body"]["Component"]["uses"] =
                json!([{ "target": { "kind": "component", "id": "orders" } }]);
        }
    });
    let bundle = Bundle::of(&inspected, CHECKED, Some(COLLECTED)).unwrap();
    let map = super::map::generated(&bundle, &[], &Shown::default());
    let ways = |from: &str, to: &str| {
        let mut lines = map.levels["core"].lines.iter();
        let line = lines.find(|line| line.from == from && line.to == to);
        line.map(|line| (line.both, line.mutual))
    };
    assert_eq!(ways("handy", "orders"), Some((true, false)));
    assert_eq!(ways("orders", "slips"), Some((true, true)));
}

#[test]
fn the_people_stand_left_of_the_systems_in_the_rows_of_those_they_use() {
    let map = super::map::generated(&bundle(), &[], &Shown::default());
    assert_eq!(map.top.left, ["staff", "handy"]);
    let rows = |map: &Generated| -> Vec<(String, usize)> {
        let rows = map.top.rows.iter();
        rows.map(|(id, row)| (id.clone(), *row)).collect()
    };
    assert_eq!(
        rows(&map),
        [("handy".to_owned(), 0), ("staff".to_owned(), 0)]
    );
    // A person with a line past the systems stands above them, where
    // the line crosses none: here the one the shop itself reaches.
    let person = |id: &'static str| {
        move |inserted: &mut Value| {
            let roles = inserted["c4_roles"].as_array_mut().unwrap();
            let role = roles.iter_mut().find(|role| role["target"]["id"] == id);
            role.unwrap()["role"] = json!("person");
        }
    };
    let map = super::map::generated(&bundle_with(person("printers")), &[], &Shown::default());
    // Who starts no line is no driver, and the drivers come first.
    assert_eq!(map.top.drivers, ["staff"]);
    assert_eq!(map.top.left, ["staff", "printers", "handy"]);
    assert_eq!(
        rows(&map),
        [
            ("handy".to_owned(), 2),
            ("printers".to_owned(), 0),
            ("staff".to_owned(), 2)
        ]
    );
    let shop = &map.levels["shop"];
    assert_eq!(shop.outer["printers"], Outer(Side::Left, -30));
    assert_eq!(shop.outer["staff"], Outer(Side::Left, 190));
    assert_eq!(shop.outer["handy"], Outer(Side::Left, 190));
    // With people alone, or systems alone, there is one column, as ever.
    let map = super::map::generated(&bundle_with(person("handy")), &[], &Shown::default());
    assert_eq!(map.top.left, ["handy", "staff"]);
    assert!(map.top.rows.is_empty());
    let shop = &map.levels["shop"];
    assert_eq!(shop.outer["handy"], Outer(Side::Left, 25));
    assert_eq!(shop.outer["staff"], Outer(Side::Left, 135));
}

#[test]
fn a_node_is_drawn_as_its_role_says_in_the_place_of_what_it_is_inside_of() {
    let map = super::map::generated(&bundle(), &[], &Shown::default());
    let node = |id: &str| &map.nodes[id];
    assert_eq!(node("staff").kind, NodeKind::Person);
    assert_eq!(node("staff").icon.as_deref(), Some("person"));
    assert_eq!(node("handy").kind, NodeKind::Outside);
    assert_eq!(node("shop").kind, NodeKind::Part);
    assert_eq!(node("handy").icon.as_deref(), Some("phone"));
    assert_eq!(node("shop").icon.as_deref(), Some("box"));
    assert_eq!(node("core").icon.as_deref(), Some("server"));
    assert_eq!(node("orders").kind, NodeKind::Part);
    assert_eq!(node("orders").name, "Orders");
    // A container says its technology, and where its code is only where
    // it is chosen; a part says where its code is in its container's.
    assert_eq!(node("core").code.as_deref(), Some("Bun container"));
    assert_eq!(node("core").owns, ["apps/core/src"]);
    assert_eq!(node("orders").code.as_deref(), Some("orders"));
    assert_eq!(node("orders").owns, ["apps/core/src/orders"]);
    assert_eq!(
        node("printer_driver").code.as_deref(),
        Some("apps/printer/src")
    );
    assert_eq!(node("shop").code, None);
    // The orders are in the core, which is in the shop, which says where.
    assert_eq!(node("orders").place.as_deref(), Some("device"));
    assert_eq!(node("printer_driver").place.as_deref(), Some("printer_box"));
    assert_eq!(node("staff").place, None);
    let places: Vec<(&str, &str)> = (map.places.iter())
        .map(|(id, place)| (id.as_str(), place.name.as_str()))
        .collect();
    assert_eq!(
        places,
        [
            ("device", "Store device"),
            ("floor", "Shop floor"),
            ("kitchen", "Kitchen"),
            ("printer_box", "Printer box"),
        ]
    );
}

#[test]
fn a_file_is_of_the_component_whose_glob_says_the_most_of_its_path() {
    let files = [
        "apps/core/src/orders/rules.ts",
        "apps/core/src/slips/queue.ts",
        "apps/core/src/entry.ts",
        "apps/printer/src/driver.ts",
        "specs/quint/order/verify.qnt",
    ];
    let files: Vec<String> = files.iter().map(|file| (*file).to_owned()).collect();
    let map = super::map::generated(&bundle(), &files, &in_the_shop());
    let owner = |file: &str| map.files.get(file).map(String::as_str);
    assert_eq!(
        owner("directories/shop/apps/core/src/orders/rules.ts"),
        Some("orders")
    );
    assert_eq!(
        owner("directories/shop/apps/core/src/slips/queue.ts"),
        Some("slips")
    );
    // The core has components inside it, and owns itself what none of
    // them does.
    assert_eq!(
        owner("directories/shop/apps/core/src/entry.ts"),
        Some("core")
    );
    assert_eq!(
        owner("directories/shop/apps/printer/src/driver.ts"),
        Some("printer_driver")
    );
    assert_eq!(owner("directories/shop/specs/quint/order/verify.qnt"), None);
}

#[test]
fn a_file_the_module_leaves_out_is_of_no_component() {
    let files = [
        "apps/core/src/orders/rules.ts",
        "apps/core/src/orders/generated/api.ts",
        "apps/core/src/orders/generated/deep/model.ts",
        "apps/core/src/slips/queue.gen.ts",
        "apps/core/src/slips/deep/queue.gen.ts",
    ];
    let files: Vec<String> = files.iter().map(|file| (*file).to_owned()).collect();
    let owned = |ignore: &[&str]| {
        let mut bundle = bundle();
        bundle.ignore = ignore.iter().map(|glob| (*glob).to_owned()).collect();
        let map = super::map::generated(&bundle, &files, &in_the_shop());
        let from = "directories/shop/apps/core/src/";
        let owned = map.files.keys().map(|file| file[from.len()..].to_owned());
        owned.collect::<Vec<String>>()
    };
    assert_eq!(owned(&[]).len(), 5);
    // A `**` takes every folder below, and a `*` stays in one, as in
    // `owns`. A glob that does not read leaves nothing out.
    assert_eq!(
        owned(&[
            "apps/core/src/orders/generated/**",
            "apps/core/src/slips/*.gen.ts",
            "apps/core/src/slips/[",
        ]),
        ["orders/rules.ts", "slips/deep/queue.gen.ts"]
    );
}

#[test]
fn the_module_says_what_is_left_out_or_nothing_is() {
    assert_eq!(read::run::ignored(MODULE), ["specs/**"]);
    let none: [&str; 0] = [];
    for module in [
        "",
        "[package]\nname = \"shop\"\n",
        "[ael]\npacks = [\"security\"]\n",
        "[ael]\nignore = \"specs/**\"\n",
        "[ael]\nignore = [\"specs/**\", 1]\n",
        "[ael\nignore = [\"specs/**\"]\n",
    ] {
        assert_eq!(read::run::ignored(module), none, "{module}");
    }
}

#[test]
fn a_level_holds_the_components_inside_it_and_nothing_else() {
    let files = [
        "apps/core/src/orders/rules.ts",
        "apps/core/src/entry.ts",
        "apps/printer/src/driver.ts",
    ];
    let files: Vec<String> = files.iter().map(|file| (*file).to_owned()).collect();
    let bundle = bundle();
    let map = super::map::generated(&bundle, &files, &Shown::default());
    // The core owns a file itself, and the shop's containers are in its
    // level as the core's parts are in the core's.
    assert_eq!(map.files["apps/core/src/entry.ts"], "core");
    let parts = |level: &str| -> Vec<&str> {
        let parts = map.levels[level].parts.keys();
        parts.map(String::as_str).collect()
    };
    assert_eq!(parts("core"), ["orders", "slips"]);
    assert_eq!(parts("shop"), bundle.inside("shop").collect::<Vec<_>>());
    assert_eq!(map.levels.keys().collect::<Vec<_>>(), ["core", "shop"]);
    let declared: Vec<&String> = bundle.components.keys().collect();
    assert_eq!(map.nodes.keys().collect::<Vec<_>>(), declared);

    // A component in no level, with none inside it, owns its files and
    // opens on nothing; a system around the project owns what it says.
    let inspected = inspected_with(|id, found| match id {
        "printer_driver" => {
            found["entity"]["body"]["Component"]
                .as_object_mut()
                .unwrap()
                .remove("parent");
        }
        "printers" => found["impl_binding"] = json!({ "owns": ["apps/core/src/entry.ts"] }),
        _ => {}
    });
    let bundle = Bundle::of(&inspected, CHECKED, Some(COLLECTED)).unwrap();
    let map = super::map::generated(&bundle, &files, &Shown::default());
    assert_eq!(map.files["apps/printer/src/driver.ts"], "printer_driver");
    assert_eq!(map.files["apps/core/src/entry.ts"], "printers");
    assert_eq!(map.levels.keys().collect::<Vec<_>>(), ["core", "shop"]);
    let declared: Vec<&String> = bundle.components.keys().collect();
    assert_eq!(map.nodes.keys().collect::<Vec<_>>(), declared);
}

#[test]
fn the_states_are_told_with_who_writes_them_and_what_the_check_found_as_drift() {
    let checked = json!({ "diagnostics": [
        { "severity": "error", "rule": "arch/forbidden-dep", "message": "slips imports orders",
          "entity": { "kind": "component", "id": "slips" },
          "loc": { "file": ".ael/system.k", "line": 61 } },
        { "severity": "warning", "rule": "pin/needs-update", "message": "run `ael pin`" },
    ] });
    let bundle = Bundle::of(INSPECTED, &checked.to_string(), Some(COLLECTED)).unwrap();
    let map = super::map::generated(&bundle, &[], &in_the_shop());
    assert_eq!(map.states.len(), 1);
    assert_eq!(map.states[0].id, "orders::accepted");
    assert_eq!(map.states[0].name, "Accepted orders");
    assert_eq!(map.states[0].node, "orders");
    assert_eq!(map.states[0].writers[0].node, "orders");
    assert!(map.states[0].writers[0].listed);
    assert_eq!(map.drift.len(), 2);
    assert_eq!(map.drift[0].kind, DriftKind::Spec);
    assert_eq!(map.drift[0].id, "spec:arch/forbidden-dep:component.slips");
    assert_eq!(map.drift[0].nodes, ["slips"]);
    assert_eq!(
        map.drift[0].text,
        "arch/forbidden-dep (error): slips imports orders"
    );
    assert_eq!(map.drift[0].at[0].file, "directories/shop/.ael/system.k");
    assert_eq!(map.drift[0].at[0].line, 61);
    assert_eq!(map.drift[1].nodes, [] as [&str; 0]);
}

#[test]
fn a_map_is_the_same_each_time_it_is_drawn() {
    let (one, other) = (bundle(), bundle());
    let files = vec!["apps/core/src/entry.ts".to_owned()];
    let draw = |bundle: &Bundle| {
        serde_json::to_string(&super::map::generated(bundle, &files, &Shown::default())).unwrap()
    };
    assert_eq!(draw(&one), draw(&other));
}

#[test]
fn a_repository_with_no_roles_is_drawn_from_its_components_alone() {
    let map = super::map::generated(
        &Bundle::of(INSPECTED, CHECKED, None).unwrap(),
        &[],
        &Shown::default(),
    );
    assert_eq!(map.top.center, "shop");
    // Every external is a system with no role to say who is a person;
    // with no boundary, the lines are those `uses` says. The one nobody
    // is behind is the driver, and comes first.
    assert_eq!(map.top.drivers, ["staff"]);
    assert_eq!(map.top.left, ["staff", "handy"]);
    assert_eq!(map.top.right, ["printers"]);
    assert_eq!(map.nodes["staff"].icon.as_deref(), Some("globe"));
    let core: Vec<(&str, &str)> = (map.levels["core"].lines.iter())
        .map(|line| (line.from.as_str(), line.to.as_str()))
        .collect();
    assert_eq!(
        core,
        [
            ("handy", "orders"),
            ("orders", "slips"),
            ("slips", "printer_driver")
        ]
    );
}

#[test]
fn a_contract_is_written_as_cox_reads_one_in_the_folder_of_its_specification() {
    let bundle = bundle();
    let written = written(&bundle);
    assert_eq!(written.id, "order");
    assert_eq!(written.folder, "specs/quint/order");
    let said = said(&written);
    assert_eq!(said["title"], "An order reaches the kitchen once");
    assert_eq!(said["map"], "ael");
    assert_eq!(said["model"]["file"], "verify.qnt");
    assert_eq!(said["model"]["main"], "VerifyOrder");
    assert_eq!(said["model"]["checker"], "tlc");
    assert_eq!(
        said["invariants"],
        json!([
            { "id": "no_duplicate_order",
              "says": "The orders the shop accepts never outnumber the orders staff tried to send." },
            { "id": "slip_printed_once",
              "says": "The slips the kitchen printers put on paper never outnumber the orders the shop accepted." },
        ])
    );
    assert_eq!(
        said["model"]["properties"],
        json!({ "no_duplicate_order": "noDuplicateOrderHolds", "slip_printed_once": "slipPrintedOnceHolds" })
    );
    assert_eq!(
        said["model"]["reaches"]["no_duplicate_order"],
        json!([{ "val": "orderAccepted", "scene": "VerifyOrder" }])
    );
    assert_eq!(
        said["see"],
        json!([{ "node": "handy" }, { "node": "shop" }, { "node": "printers" }])
    );
    // Of the components its invariants are about, those of the code.
    assert_eq!(
        said["paths"],
        json!([
            "apps/core/src/orders",
            "apps/core/src/slips",
            "apps/printer/src"
        ])
    );
    // What `ael check` found of nothing of the contract is not its note.
    assert_eq!(written.notes, [] as [&str; 0]);
    // All that reads a contract reads it.
    let table = crate::contracts::contract::read_declared(&written.text).unwrap();
    assert_eq!(table, ["no_duplicate_order", "slip_printed_once"]);
}

#[test]
fn an_actor_is_told_by_the_contract_then_its_role_then_its_component() {
    let bundle = bundle_with(|inserted| {
        let handy = &mut inserted["contracts"][0]["actors"][0];
        handy["module"] = json!("HandyInOrder");
        handy["note"] = json!("As this contract sees the handy.");
    });
    let said = said(&written(&bundle));
    let actors = said["model"]["actors"].as_array().unwrap();
    assert_eq!(actors.len(), 3);
    assert_eq!(
        actors[0],
        json!({
            "id": "handy", "name": "Handy", "module": "HandyInOrder", "map": "handy",
            "role": "outside",
            "observes": [{ "name": "handyWishes", "var": "wished",
                           "says": "How many orders staff tried to send." }],
            "note": "As this contract sees the handy.",
        })
    );
    // The contract says nothing of the shop but a note: the rest is its role's.
    assert_eq!(actors[1]["role"], "system");
    assert_eq!(actors[1]["module"], "VerifyOrder");
    assert_eq!(actors[1]["states"][0]["var"], "accepted");
    assert_eq!(
        actors[1]["note"],
        "The whole shop is one actor of this contract."
    );
    assert_eq!(
        actors[2],
        json!({ "id": "printers", "name": "Kitchen printers", "map": "printers", "role": "outside" })
    );
    let person = bundle_with(|inserted| {
        inserted["contracts"][0]["actors"][0]["comp"]["id"] = json!("staff");
    });
    assert_eq!(
        self::said(&written(&person))["model"]["actors"][0]["role"],
        "person"
    );
}

#[test]
fn a_boundary_and_an_action_are_told_of_the_actors_their_ends_are_inside_of() {
    let said = said(&written(&bundle()));
    let boundaries = said["model"]["boundaries"].as_array().unwrap();
    // `handy_api` ends at the orders, inside the core, inside the shop.
    assert_eq!(boundaries[0]["id"], "handy_api");
    assert_eq!(boundaries[0]["from"], "handy");
    assert_eq!(boundaries[0]["to"], "shop");
    assert_eq!(boundaries[0]["map"], json!(["handy", "shop"]));
    assert_eq!(boundaries[0]["direction"], "both");
    assert_eq!(boundaries[0]["sync"], "sync");
    assert_eq!(boundaries[0]["protocol"], "HTTP on the store network");
    assert_eq!(
        boundaries[0]["evidence"]["direction"]["basis"],
        "POST /orders"
    );
    assert_eq!(boundaries[0]["faults"][0]["id"], "drop_answer");
    assert_eq!(boundaries[1]["map"], json!(["shop", "printers"]));
    assert_eq!(boundaries[1]["irreversible"], true);
    assert_eq!(
        said["model"]["actions"],
        json!({
            // Of the boundary, which the action is then of.
            "handySends": { "from": "handy", "to": "shop", "role": "external",
                            "label": "Send order", "boundary": "handy_api" },
            "answerLost": { "from": "shop", "to": "handy", "role": "fault", "reply": true,
                            "lost": true, "fault": "drop_answer", "boundary": "handy_api" },
            // Of the contract.
            "shopAccepts": { "from": "shop", "role": "system", "label": "Accept order" },
            "printerPrints": { "from": "shop", "to": "printers", "role": "system",
                               "boundary": "printer_poll" },
        })
    );
}

#[test]
fn the_contract_says_an_action_in_place_of_what_a_boundary_says_of_it() {
    let bundle = bundle_with(|inserted| {
        inserted["contracts"][0]["actions"]["handySends"] = json!({ "from": "handy", "to": "core", "label": "Send it", "reply": false, "lost": false });
    });
    let said = said(&written(&bundle));
    assert_eq!(
        said["model"]["actions"]["handySends"],
        json!({ "from": "handy", "to": "shop", "label": "Send it" })
    );
}

#[test]
fn the_code_an_action_enters_is_told_of_it_whether_a_boundary_or_the_contract_says_it() {
    let code = json!([
        { "code": "apps/core/src/orders/rules.ts", "has": "decidePlaceOrder" },
        { "code": "apps/core/src/orders/rules.ts:1-9" },
    ]);
    let bundle = bundle_with(|inserted| {
        inserted["contracts"][0]["actions"]["shopAccepts"]["code"] = code.clone();
        for boundary in inserted["boundaries"].as_array_mut().unwrap() {
            if let Some(sends) = boundary.pointer_mut("/actions/handySends") {
                sends["code"] = code.clone();
            }
        }
    });
    let actions = said(&written(&bundle))["model"]["actions"].clone();
    let named = |code: &Value| -> Vec<(Value, Value)> {
        let places = code.as_array().unwrap().iter();
        places
            .map(|place| (place["code"].clone(), place["has"].clone()))
            .collect()
    };
    for action in ["shopAccepts", "handySends"] {
        assert_eq!(named(&actions[action]["code"]), named(&code), "{action}");
    }
    assert_eq!(actions["printerPrints"].get("code"), None);
    let none = bundle_with(|inserted| {
        inserted["contracts"][0]["actions"]["shopAccepts"]["code"] = json!([]);
    });
    let actions = said(&written(&none))["model"]["actions"].clone();
    assert_eq!(actions["shopAccepts"]["code"], json!([]));
}

#[test]
fn the_pairs_and_what_is_not_verified_are_told_of_the_model() {
    let said = said(&written(&bundle()));
    assert_eq!(
        said["model"]["pairs"][0]["links"][0]["quint"],
        json!([{ "in": "shopAccepts", "has": "accepted < wished" }])
    );
    assert_eq!(
        said["model"]["pairs"][0]["links"][0]["role"],
        "precondition"
    );
    assert_eq!(
        said["model"]["pairs"][0]["links"][0]["code"][0]["code"],
        "apps/core/src/orders/rules.ts"
    );
    // What the binding of an invariant says is not tested, then what
    // the contract says is not verified.
    assert_eq!(
        said["model"]["unverified"],
        json!([
            { "property": "slip_printed_once",
              "says": "No test covers a printer that prints a slip and loses power before the driver hears of it." },
            { "property": "no_duplicate_order", "says": "The model has two orders at most.", "gap_id": "G1" },
        ])
    );
    let bare = bundle_with(|inserted| {
        inserted["contracts"][0]["pairs"][0]["links"][0]["quint"] = json!([{ "has": "accepted" }]);
    });
    let bare = self::said(&written(&bare));
    assert_eq!(
        bare["model"]["pairs"][0]["links"][0]["quint"],
        json!(["accepted"])
    );
}

#[test]
fn what_a_contract_names_that_is_not_there_is_noted_and_the_rest_is_read() {
    let checked = json!({ "diagnostics": [
        { "severity": "error", "rule": "arch/invariant-coverage", "message": "not preserved",
          "entity": { "kind": "invariant", "id": "slip_printed_once" } },
        { "severity": "error", "rule": "arch/forbidden-dep", "message": "slips imports orders",
          "entity": { "kind": "component", "id": "slips" } },
        { "severity": "error", "rule": "arch/other", "message": "of the staff",
          "entity": { "kind": "component", "id": "staff" } },
    ] });
    let mut collected: Value = serde_json::from_str(COLLECTED).unwrap();
    let inserted = &mut collected["cox_bundle"];
    inserted["checks"][0]["observes"] =
        json!(["Handy::handyWishes", "wished", "accepted", "kitchenHeat"]);
    inserted["contracts"][0]["actions"]["staffAsks"] =
        json!({ "from": "staff", "reply": false, "lost": false });
    inserted["boundaries"].as_array_mut().unwrap().remove(1);
    inserted["contracts"][0]["unverified"][0]["invariant"]["id"] = json!("slip_printed_once");
    inserted["checks"].as_array_mut().unwrap().remove(1);
    let bundle = Bundle::of(
        INSPECTED,
        &checked.to_string(),
        Some(&collected.to_string()),
    )
    .unwrap();
    let written = written(&bundle);
    let noted = |what: &str| {
        let found = written.notes.iter().any(|note| note.contains(what));
        assert!(found, "no note says {what}: {:#?}", written.notes);
    };
    noted("observes `kitchenHeat`, which no actor or boundary of the contract `order`");
    noted(
        "the action `staffAsks` names `staff`, which is no actor of the contract `order` and inside none, and is left out",
    );
    noted("names the boundary `printer_poll`, which has no BoundaryProfile");
    noted("says `slip_printed_once` is not verified, and no QuintCheck of that invariant");
    // Of the shop's own, by the actor it is inside of; not of the staff's.
    noted("ael check: arch/forbidden-dep (error): slips imports orders");
    assert_eq!(written.notes.len(), 5, "{:#?}", written.notes);
    crate::contracts::contract::read_declared(&written.text).unwrap();
    let said = said(&written);
    assert_eq!(said["model"]["boundaries"].as_array().unwrap().len(), 1);
    assert_eq!(said["model"]["actions"]["staffAsks"], Value::Null);
    assert_eq!(said["invariants"].as_array().unwrap().len(), 1);
}

#[test]
fn a_contract_whose_file_is_in_no_folder_is_not_written() {
    let bundle = bundle_with(|inserted| inserted["contracts"][0]["file"] = json!("verify.qnt"));
    let (id, why) = super::contract::written(&bundle).remove(0).unwrap_err();
    assert_eq!(id, "order");
    assert!(why[0].contains("is in no folder"), "{why:?}");
}

#[test]
fn a_repository_is_read_once_for_each_state_of_its_ael_folder() {
    let shop = Shop::new();
    let repository = shop.repository();
    assert!(shop.ael().is_backed());
    assert!(!Workspace::beside(shop.root()).is_backed());
    let first = shop.ael().read();
    assert_eq!(first.bundle.as_ref().unwrap(), &bundle());
    let runs = shop.runs();
    assert_eq!(runs.len(), 3, "{runs:#?}");
    let root = repository.display();
    assert_eq!(
        runs[0],
        format!("ael --no-daemon --root {root} inspect --all --json")
    );
    assert_eq!(
        runs[1],
        format!("ael --no-daemon --root {root} check --json")
    );
    // The schemas are imported, and never given.
    let home = shop.root().join("kcl-home/packages");
    assert_eq!(
        runs[2],
        format!(
            "kcl run cox/order.k system.k _cox_collect.k --format json --disable_none (lock {})",
            home.display()
        )
    );
    // A page that asks again and again runs nothing.
    for _ in 0..5 {
        assert_eq!(shop.ael().read().stamp, first.stamp);
    }
    assert_eq!(shop.runs().len(), 3);
    // Code is no part of `.ael/`.
    shop.write("apps/core/src/entry.ts", "export const entry = 'core 2';\n");
    shop.ael().read();
    assert_eq!(shop.runs().len(), 3);
    shop.write(".ael/cox/order.k", "import ext.cox\n# Nothing more.\n");
    let again = shop.ael().read();
    assert_ne!(again.stamp, first.stamp);
    assert_eq!(shop.runs().len(), 6);
}

#[test]
fn reading_leaves_nothing_in_the_ael_folder_but_what_ael_generates() {
    let shop = Shop::new();
    let ael = shop.repository().join(".ael");
    shop.ael().read().bundle.as_ref().unwrap();
    let mut left: Vec<String> = std::fs::read_dir(&ael)
        .unwrap()
        .map(|entry| entry.unwrap().file_name().into_string().unwrap())
        .collect();
    left.sort();
    // `kcl` wrote its lock where it ran, which is gone with the folder.
    assert_eq!(
        left,
        [".gen", ".gitignore", "cox", "ext", "kcl.mod", "system.k"]
    );
    assert_eq!(
        run_git(&shop.repository(), &["status", "--porcelain"]).unwrap(),
        ""
    );
    let temporary: Vec<_> = std::fs::read_dir(std::env::temp_dir())
        .unwrap()
        .filter_map(Result::ok)
        .filter(|entry| {
            let name = entry.file_name().into_string().unwrap_or_default();
            // Another test's folder may be there while that test reads.
            let of_this_shop = std::fs::read_link(entry.path().join("system.k"))
                .is_ok_and(|linked| linked.starts_with(shop.root()));
            name.starts_with(&format!("cox-ael-{}-", std::process::id())) && of_this_shop
        })
        .collect();
    assert!(temporary.is_empty(), "{temporary:?}");
}

#[test]
fn a_program_that_answers_nothing_is_the_reason_nothing_is_read() {
    let shop = Shop::new();
    program(
        &shop.root().join("bin/kcl"),
        "#!/bin/sh\necho 'error[E2F04]: CannotFindModule' >&2\nexit 1\n",
    );
    let read = shop.ael().read();
    let why = read.bundle.as_ref().unwrap_err();
    assert!(
        why[0].starts_with("`kcl run` answered nothing: error[E2F04]"),
        "{why:?}"
    );
    // It stands until `.ael/` changes: the page does not run it again.
    shop.ael().read();
    assert_eq!(shop.runs().len(), 2);
    let told = shop.maps().told(shop.root(), Some("shop/ael"), false);
    assert_eq!(told.state, crate::map::State::Invalid);
    assert_eq!(&told.problems, why);
    let crate::contracts::contract::Contracts::Listed(listing) =
        crate::contracts::contract::listed(shop.root(), None)
    else {
        panic!("not listed");
    };
    assert_eq!(listing.contracts.len(), 1);
    assert_eq!(listing.contracts[0].name, "shop/ael");
    let crate::contracts::contract::Glance::Invalid { first, .. } = &listing.contracts[0].glance
    else {
        panic!("{:?}", listing.contracts[0].glance);
    };
    assert_eq!(first, &why[0]);
}

#[test]
fn the_map_of_an_ael_repository_is_told_before_any_index() {
    let shop = Shop::new();
    let names: Vec<String> = (crate::map::list(shop.root()).into_iter())
        .map(|named| named.name)
        .collect();
    assert_eq!(names, ["shop/ael"]);
    shop.write(
        "apps/core/src/orders/rules.ts",
        "export const changed = 1;\n\n",
    );
    let maps = shop.maps();
    let told = maps.told(shop.root(), Some("shop/ael"), false);
    // These maps know no indexer for the shop's code, which they say:
    // the map is told as `.ael/` tells it all the same.
    assert_eq!(told.state, crate::map::State::Incomplete);
    assert_eq!(told.problems, [] as [&str; 0]);
    assert_eq!(told.indexes.len(), 1);
    assert_eq!(told.indexes[0].directory, "directories/shop");
    let unknown = crate::map::IndexState::Unknown { known: Vec::new() };
    assert_eq!(told.indexes[0].state, unknown);
    assert_eq!(told.file, Some(shop.root().join("directories/shop/.ael")));
    let map = told.map.as_ref().unwrap();
    assert_eq!(map.top.center, "shop");
    assert_eq!(
        map.files["directories/shop/apps/core/src/orders/rules.ts"],
        "orders"
    );
    // What changed in a file falls on its box, and on those around it.
    for node in ["orders", "core", "shop"] {
        assert_eq!(told.changed[node].files, 1, "{node}: {:?}", told.changed);
    }
    assert!(!told.changed.contains_key("slips"));
    // It is the project's first.
    let first = maps.told(shop.root(), None, false);
    assert_eq!(first.name.as_deref(), Some("shop/ael"));
    // A chat that works in the repository names its map without it.
    let near = maps.told(&shop.repository(), Some("ael"), false);
    assert_eq!(near.file, Some(shop.repository().join(".ael")));
    assert_eq!(near.map.as_ref().unwrap().top.center, "shop");
}

#[test]
fn a_contract_of_an_ael_repository_is_listed_told_and_bound_as_any_other() {
    let shop = Shop::new();
    let root = shop.root();
    let project = crate::contracts::named::Project::of(root);
    assert_eq!(crate::contracts::contract::names(&project), ["shop/order"]);
    let crate::contracts::contract::Contracts::Listed(listing) =
        crate::contracts::contract::listed(root, None)
    else {
        panic!("not listed");
    };
    assert_eq!(listing.contracts[0].name, "shop/order");
    assert_eq!(listing.contracts[0].file, "directories/shop/.ael");
    let crate::contracts::contract::Glance::Reads { title, .. } = &listing.contracts[0].glance
    else {
        panic!("{:?}", listing.contracts[0].glance);
    };
    assert_eq!(title, "An order reaches the kitchen once");
    // The page is told the list again only once something changed.
    let crate::contracts::contract::Contracts::Same { .. } =
        crate::contracts::contract::listed(root, Some(&listing.tag))
    else {
        panic!("told again");
    };

    let told = crate::contracts::contract::told(root, "shop/order", None);
    let crate::contracts::contract::Told::Drawn {
        file,
        contract,
        tag,
        ..
    } = &told
    else {
        panic!("{told:?}");
    };
    assert_eq!(file, "directories/shop/.ael");
    let drawn = serde_json::to_value(contract).unwrap();
    assert_eq!(drawn["title"], "An order reaches the kitchen once");
    let model = &drawn["model"];
    assert_eq!(model["main"], "VerifyOrder");
    assert_eq!(model["files"][0]["name"], "verify.qnt");
    let actors: Vec<&str> = (model["actors"].as_array().unwrap().iter())
        .map(|actor| actor["id"].as_str().unwrap())
        .collect();
    assert_eq!(actors, ["handy", "shop", "printers"]);
    assert_eq!(model["boundaries"][0]["map"], json!(["handy", "shop"]));
    let properties: Vec<&str> = (model["properties"].as_array().unwrap().iter())
        .map(|property| property["id"].as_str().unwrap())
        .collect();
    assert_eq!(properties, ["no_duplicate_order", "slip_printed_once"]);
    assert_eq!(model["properties"][0]["val"], "noDuplicateOrderHolds");
    let crate::contracts::contract::Told::Same { .. } =
        crate::contracts::contract::told(root, "shop/order", Some(tag))
    else {
        panic!("told again");
    };

    let of_model = crate::contracts::contract::of_model(&project, "order", Some("shop")).unwrap();
    assert_eq!(of_model.name, "shop/order");
    assert_eq!(
        of_model.home.folder(),
        shop.repository().join("specs/quint/order")
    );
    assert_eq!(
        of_model.home.model(),
        shop.repository().join("specs/quint/order/model")
    );
    assert_eq!(of_model.said.main, "VerifyOrder");
    assert_eq!(of_model.files.unwrap().all[0].0, "verify.qnt");
    let bound = crate::contracts::contract::bound(&project, "shop/order", None).unwrap();
    assert_eq!(
        bound.invariants(),
        ["no_duplicate_order", "slip_printed_once"]
    );
    assert_eq!(bound.file, "directories/shop/.ael");
    assert_eq!(
        bound.evidence_file,
        "directories/shop/specs/quint/order/evidence.json"
    );
    let (_, unpaired) = crate::contracts::contract::unpaired(root, "shop/order").unwrap();
    assert!(unpaired.map.is_empty(), "{:?}", unpaired.map);

    // The runs of its model are kept beside its specification.
    let shelves = crate::contracts::shelf::Shelf::of(&project.places[1]);
    let model = shelves
        .iter()
        .find(|shelf| shelf.holds == crate::contracts::shelf::Holds::Model("order".to_owned()));
    assert_eq!(
        model.unwrap().folder(),
        shop.repository().join("specs/quint/order/model")
    );
    assert_eq!(model.unwrap().home(), Some(of_model.home));
    assert_eq!(shop.runs().len(), 3);
}

/// The shop's contract with a second model of the whole shop, in a folder
/// of its own, changed by `change`.
fn opened_up(change: impl FnOnce(&mut Value)) -> impl FnOnce(&mut Value) {
    |inserted| {
        let mut inside = json!({
            "of": { "kind": "component", "id": "shop" },
            "file": "specs/quint/order/inside/verify.qnt",
            "main": "VerifyInside",
            "checker": "tlc",
            "actors": [
                { "comp": { "kind": "component", "id": "handy" } },
                { "comp": { "kind": "component", "id": "orders" } },
                { "comp": { "kind": "component", "id": "printers" } },
            ],
            "boundaries": [{
                "interface": { "kind": "interface", "id": "handy_api" },
                "flight": true,
                "states": [{ "var": "orders", "kind": "outbound" }],
                "faults": [{ "name": "The order is lost", "status": "active", "actions": ["orderLost"] }],
            }],
            "reaches": {
                "no_duplicate_order": ["orderStored"],
                "slip_printed_once": ["slipPrinted"],
            },
        });
        change(&mut inside);
        inserted["contracts"][0]["inside"] = inside;
    }
}

#[test]
fn the_second_model_of_a_contract_is_written_after_it_held_to_its_promises() {
    let bundle = bundle_with(opened_up(|_| ()));
    assert_eq!(bundle.problems, [] as [&str; 0]);
    let all = super::contract::written(&bundle);
    let [Ok(outer), Ok(inner)] = all.as_slice() else {
        panic!("{all:?}");
    };
    assert_eq!(
        (outer.inside.as_deref(), outer.inner),
        (Some("shop"), false)
    );
    assert_eq!((inner.inside.as_deref(), inner.inner), (None, true));
    assert_eq!(inner.id, "order.inside");
    assert_eq!(inner.folder, "specs/quint/order/inside");
    let (outer, inner) = (said(outer), said(inner));
    assert_eq!(inner["title"], outer["title"]);
    assert_eq!(inner["invariants"], outer["invariants"]);
    assert_eq!(inner["model"]["properties"], outer["model"]["properties"]);
    assert_eq!(inner["model"]["main"], "VerifyInside");
    assert_eq!(
        inner["model"]["reaches"]["no_duplicate_order"],
        json!([{ "val": "orderStored", "scene": "VerifyInside" }])
    );
    assert_eq!(
        inner["model"]["boundaries"][0]["faults"][0]["name"],
        "The order is lost"
    );
    assert_eq!(inner["model"]["boundaries"][0]["flight"], true);
    assert_eq!(outer["model"]["boundaries"][0]["flight"], Value::Null);
    assert_eq!(
        outer["model"]["boundaries"][0]["faults"][0]["name"],
        "The answer is lost"
    );
}

#[test]
fn what_a_second_model_leaves_out_of_its_contract_is_a_problem() {
    let bundle = bundle_with(opened_up(|inside| {
        inside["reaches"] = json!({ "slip_printed_once": ["slipPrinted"], "be_quick": ["fast"] });
    }));
    let problems = bundle.problems.join("\n");
    assert!(
        problems.contains("says no `reaches` of `no_duplicate_order`"),
        "{problems}"
    );
    assert!(
        problems.contains("says the `reaches` of `be_quick`"),
        "{problems}"
    );
    // One that cannot be kept apart from the contract takes that with it.
    let bundle = bundle_with(opened_up(|inside| {
        inside["file"] = json!("specs/quint/order/inside.qnt");
    }));
    let all = super::contract::written(&bundle);
    let [Err((id, problems))] = all.as_slice() else {
        panic!("{all:?}");
    };
    assert_eq!(id, "order");
    assert!(problems[0].contains("a folder of its own"), "{problems:?}");
}

#[test]
fn a_second_model_goes_with_its_contract_where_that_is_not_written() {
    let bundle = bundle_with(|inserted| {
        opened_up(|_| ())(inserted);
        inserted["contracts"][0]["file"] = json!("verify.qnt");
    });
    let all = super::contract::written(&bundle);
    assert!(
        matches!(&all[..], [Err((id, _))] if id == "order"),
        "{all:?}"
    );
}

#[test]
fn a_contract_says_the_actions_of_a_boundary_in_place_of_its_profile() {
    let bundle = bundle_with(opened_up(|inside| {
        let lost = json!({ "from": "handy", "label": "is lost" });
        inside["boundaries"][0]["actions"] = json!({ "orderLost": lost });
    }));
    let all = super::contract::written(&bundle);
    let [Ok(outer), Ok(inner)] = all.as_slice() else {
        panic!("{all:?}");
    };
    let names = |written| {
        let actions = said(written)["model"]["actions"].clone();
        let of = actions.as_object().unwrap().keys().cloned();
        of.collect::<Vec<_>>()
    };
    assert!(names(outer).contains(&"answerLost".to_owned()));
    assert_eq!(names(inner), ["orderLost"]);
}

#[test]
fn a_boundary_whose_messages_are_on_their_way_says_what_keeps_them() {
    let bundle = bundle_with(opened_up(|inside| {
        inside["boundaries"][0]["states"][0]["kind"] = json!("persist");
    }));
    assert_eq!(
        bundle.problems,
        [
            "the QuintContract `order.inside` says `flight` of `handy_api`, and no state of it \
             has the kind `outbound` or `inbound`, which keep what is on its way"
        ]
    );
}

#[test]
fn a_second_model_is_told_with_its_contract_and_not_beside_it() {
    use crate::contracts::contract::{Contracts, Told, listed, names, of_model, told, unpaired};

    let shop = Shop::new();
    let mut collected: Value = serde_json::from_str(COLLECTED).unwrap();
    opened_up(|_| ())(&mut collected["cox_bundle"]);
    shop.answers("collected.json", &collected.to_string());
    let verify = std::fs::read_to_string(shop.repository().join("specs/quint/order/verify.qnt"));
    let inside = verify.unwrap().replace("VerifyOrder", "VerifyInside");
    shop.specify(
        "specs/quint/order/inside/verify.qnt",
        &inside.replace("orderAccepted", "orderStored"),
    );
    let root = shop.root();
    let project = crate::contracts::named::Project::of(root);
    assert_eq!(names(&project), ["shop/order"]);
    let Contracts::Listed(listing) = listed(root, None) else {
        panic!("not listed");
    };
    assert_eq!(listing.contracts.len(), 1);

    let drawn = told(root, "shop/order", None);
    let Told::Drawn {
        contract,
        tag,
        inside: Some(inside),
        ..
    } = &drawn
    else {
        panic!("{drawn:?}");
    };
    assert_eq!(contract.model.as_ref().unwrap().main, "VerifyOrder");
    assert_eq!((&*inside.of, &*inside.name), ("shop", "shop/order.inside"));
    assert_eq!(inside.contract.model.as_ref().unwrap().main, "VerifyInside");
    let same = told(root, "shop/order", Some(tag));
    assert!(matches!(&same, Told::Same { tag: same } if same == tag));
    let (_, missing) = unpaired(root, "shop/order").unwrap();
    let of_inside = (missing.spec.iter()).any(|why| why.starts_with("inside `shop`: "));
    assert!(of_inside, "{:?}", missing.spec);

    // A change of either is told, with the other whole.
    shop.specify(
        "specs/quint/order/inside/verify.qnt",
        &inside_changed(&shop),
    );
    let again = told(root, "shop/order", Some(tag));
    let Told::Drawn {
        inside: Some(inside),
        ..
    } = &again
    else {
        panic!("{again:?}");
    };
    assert_eq!(inside.of, "shop");
    let model = of_model(&project, "order", Some("shop")).unwrap();
    assert_eq!(model.inner.as_deref(), Some("shop/order.inside"));
}

fn inside_changed(shop: &Shop) -> String {
    let file = "specs/quint/order/inside/verify.qnt";
    let text = std::fs::read_to_string(shop.repository().join(file)).unwrap();
    format!("// Changed.\n{text}")
}

#[test]
fn what_a_contract_points_at_is_named_as_the_ael_map_names_it() {
    let shop = Shop::new();
    let atlas = Atlas::of(shop.root(), Some("ael"), Some("shop"), &shop.repository());
    assert_eq!(atlas.node("orders"), Some("Orders"));
    let link = atlas.link(&Ref::Node("orders".to_owned()));
    assert_eq!(link.text, "Orders");
    assert_eq!(
        link.href.as_deref(),
        Some("cox://map/#shop%2Fael:shop/core/orders")
    );
    let between = atlas.link(&Ref::Line(["handy".to_owned(), "shop".to_owned()]));
    assert_eq!(between.text, "Handy → Shop");
    assert!(!between.missing);
    assert_eq!(
        atlas.link(&Ref::State("orders::accepted".to_owned())).text,
        "Accepted orders"
    );
    assert_eq!(
        atlas.link(&Ref::Place("kitchen".to_owned())).text,
        "Kitchen"
    );
    assert!(atlas.has_place("device"));
    assert!(atlas.link(&Ref::Node("oven".to_owned())).missing);
}

#[test]
fn a_chat_in_a_worktree_is_told_what_its_worktree_says() {
    let shop = Shop::new();
    let worktree = shop.root().join("worktrees/shop/feature");
    std::fs::create_dir_all(worktree.parent().unwrap()).unwrap();
    let at = worktree.to_str().unwrap();
    run_git(
        &shop.repository(),
        &["worktree", "add", "-q", "-b", "feature", at],
    )
    .unwrap();
    // Only the worktree has what `.ael/` tells; its checkout has none.
    run_git(&shop.repository(), &["rm", "-rq", ".ael"]).unwrap();
    run_git(&shop.repository(), &["commit", "-qm", "no ael"]).unwrap();
    let _ = std::fs::remove_dir_all(shop.repository().join(".ael"));
    assert_eq!(crate::map::list(shop.root()).len(), 0);
    let names: Vec<String> = (crate::map::list(&worktree).into_iter())
        .map(|named| named.name)
        .collect();
    assert_eq!(names, ["shop/ael"]);
    let told = shop.maps().told(&worktree, Some("ael"), false);
    assert_eq!(told.map.as_ref().unwrap().top.center, "shop");
    assert_eq!(told.file, Some(worktree.join(".ael")));
    let project = crate::contracts::named::Project::of(&worktree);
    assert_eq!(crate::contracts::contract::names(&project), ["shop/order"]);
    let of_model = crate::contracts::contract::of_model(&project, "order", Some("shop")).unwrap();
    assert_eq!(of_model.home.folder(), worktree.join("specs/quint/order"));
}

#[test]
fn a_repository_without_ael_declares_no_map_and_keeps_its_contracts_in_contracts() {
    let folder = TempDir::new();
    let project = crate::contracts::named::Project::of(folder.path());
    assert_eq!(crate::contracts::contract::names(&project), [] as [&str; 0]);
    assert_eq!(crate::map::list(folder.path()).len(), 0);
    assert_eq!(Workspace::beside(folder.path()).homes(), []);
    let home = crate::contracts::shelf::Home::kept(folder.path(), "order");
    assert_eq!(home.folder(), folder.path().join("contracts/order"));
    assert_eq!(
        home.contract(),
        folder.path().join("contracts/order/contract.json")
    );
    assert_eq!(home.local(), "contracts/order/contract.json");
    assert_eq!(home.model(), folder.path().join("contracts/order/model"));
    let declared = crate::contracts::shelf::Home {
        by: crate::contracts::shelf::By::Ael {
            spec: folder.path().to_owned(),
            folder: "specs/quint/order".to_owned(),
        },
        ..home
    };
    assert_eq!(declared.folder(), folder.path().join("specs/quint/order"));
    assert_eq!(declared.contract(), folder.path().join(".ael"));
    assert_eq!(declared.local(), ".ael");
    assert_eq!(
        declared.evidence(),
        folder.path().join("specs/quint/order/evidence.json")
    );
    assert_eq!(
        declared.runs(),
        folder.path().join("specs/quint/order/runs")
    );
}

/// Reads the shop with the real `ael` and `kcl`, named in `COX_AEL_BIN`
/// and `COX_KCL_BIN`, and holds what they answer against what is kept in
/// `testdata`: run it when either is given a new version.
#[test]
#[ignore = "runs the real ael and kcl"]
fn the_real_programs_read_the_shop() {
    let shop = Shop::new();
    let named = |variable: &str| PathBuf::from(std::env::var_os(variable).unwrap());
    let tools = Tools {
        ael: named("COX_AEL_BIN"),
        kcl: Some(named("COX_KCL_BIN")),
        kcl_home: Some(shop.root().join("kcl-home")),
    };
    let read = read::run::read_with(&shop.ael(), &tools).unwrap();
    assert_eq!(read, bundle());
    assert_eq!(
        run_git(&shop.repository(), &["status", "--porcelain"]).unwrap(),
        ""
    );
    let check = std::process::Command::new(&tools.ael)
        .args(["--no-daemon", "check", "--json"])
        .current_dir(shop.repository())
        .output()
        .unwrap();
    assert!(
        check.status.success(),
        "{}",
        String::from_utf8_lossy(&check.stdout)
    );
}

#[test]
fn a_boundary_inside_one_actor_is_left_out_and_the_rest_is_read() {
    let bundle = bundle_with(|inserted| {
        // The shop alone: both ends of each boundary but the handy's
        // are inside it, and the handy is no actor.
        let actors = inserted["contracts"][0]["actors"].as_array_mut().unwrap();
        actors.retain(|actor| actor["comp"]["id"] == "shop");
        inserted["boundaries"][1]["from_comp"]["id"] = json!("slips");
        inserted["boundaries"][1]["to_comp"]["id"] = json!("printer_driver");
        inserted["contracts"][0]["actions"] = json!({});
        inserted["contracts"][0]["pairs"] = json!([]);
    });
    let written = written(&bundle);
    let noted = |what: &str| {
        let found = written.notes.iter().any(|note| note.contains(what));
        assert!(found, "no note says {what}: {:#?}", written.notes);
    };
    noted("the BoundaryProfile of `handy_api` names `handy`, which is no actor");
    noted("names the boundary `printer_poll`, and both its ends are inside the actor `shop`");
    crate::contracts::contract::read_declared(&written.text).unwrap();
    let said = said(&written);
    assert_eq!(said["model"]["boundaries"], Value::Null);
    assert_eq!(said["model"]["actions"], Value::Null);
}

#[test]
fn each_contract_has_a_folder_of_its_own_in_the_repository_and_a_plain_id() {
    let why = |change: &dyn Fn(&mut Value)| -> String {
        let bundle = bundle_with(|inserted| change(inserted));
        let mut all = super::contract::written(&bundle);
        all.pop().unwrap().unwrap_err().1.remove(0)
    };
    let twice = why(&|inserted| {
        let mut other = inserted["contracts"][0].clone();
        other["id"] = json!("refund");
        other["file"] = json!("specs/quint/order/refund.qnt");
        inserted["contracts"].as_array_mut().unwrap().push(other);
    });
    assert!(
        twice.contains(
            "`refund` has its file in `specs/quint/order`, the folder of the contract `order`"
        ),
        "{twice}"
    );
    let above = why(&|inserted| inserted["contracts"][0]["file"] = json!("../other/verify.qnt"));
    assert!(above.contains("which is not in the repository"), "{above}");
    let top = why(&|inserted| inserted["contracts"][0]["file"] = json!("/tmp/x/verify.qnt"));
    assert!(top.contains("which is not in the repository"), "{top}");
    let named = why(&|inserted| inserted["contracts"][0]["id"] = json!("order/one"));
    assert!(
        named.contains("the id `order/one` is not letters"),
        "{named}"
    );
}

#[test]
fn a_repository_that_inserts_nothing_is_read_without_kcl() {
    let shop = Shop::new();
    std::fs::remove_dir_all(shop.repository().join(".ael/ext")).unwrap();
    std::fs::remove_dir_all(shop.repository().join(".ael/cox")).unwrap();
    std::fs::remove_file(shop.root().join("bin/kcl")).unwrap();
    let read = shop.ael().read();
    assert_eq!(read.bundle.as_ref().unwrap().components.len(), 8);
    assert_eq!(shop.runs().len(), 2);
    let told = shop.maps().told(shop.root(), Some("shop/ael"), false);
    assert_eq!(told.map.as_ref().unwrap().top.center, "shop");
    assert_eq!(
        crate::contracts::contract::names(&crate::contracts::named::Project::of(shop.root())),
        [] as [&str; 0]
    );
}

#[test]
fn the_pages_are_told_again_once_the_ael_folder_changed() {
    let shop = Shop::new();
    let root = shop.root();
    let crate::contracts::contract::Contracts::Listed(listing) =
        crate::contracts::contract::listed(root, None)
    else {
        panic!("not listed");
    };
    let crate::contracts::contract::Told::Drawn { tag, .. } =
        crate::contracts::contract::told(root, "shop/order", None)
    else {
        panic!("not drawn");
    };
    let mut collected: Value = serde_json::from_str(COLLECTED).unwrap();
    collected["cox_bundle"]["contracts"][0]["title"] = json!("An order is printed once");
    shop.answers("collected.json", &collected.to_string());
    shop.write(".ael/cox/order.k", "import ext.cox\n# Another title.\n");
    let crate::contracts::contract::Contracts::Listed(again) =
        crate::contracts::contract::listed(root, Some(&listing.tag))
    else {
        panic!("the list is told as it was");
    };
    let crate::contracts::contract::Glance::Reads { title, .. } = &again.contracts[0].glance else {
        panic!("{:?}", again.contracts[0].glance);
    };
    assert_eq!(title, "An order is printed once");
    let told = crate::contracts::contract::told(root, "shop/order", Some(&tag));
    assert!(
        matches!(told, crate::contracts::contract::Told::Drawn { .. }),
        "{told:?}"
    );
    // And once its evidence did.
    shop.write("specs/quint/order/evidence.json", "{ \"records\": [] }");
    let listed = crate::contracts::contract::listed(root, Some(&again.tag));
    assert!(matches!(
        listed,
        crate::contracts::contract::Contracts::Listed(_)
    ));
}

#[test]
fn a_contract_kept_in_contracts_is_the_one_read_by_the_name_of_both() {
    let shop = Shop::new();
    let kept = r#"{ "title": "Kept", "invariants": [{ "id": "one", "says": "One." }] }"#;
    shop.write("contracts/order/contract.json", kept);
    let crate::contracts::contract::Contracts::Listed(listing) =
        crate::contracts::contract::listed(shop.root(), None)
    else {
        panic!("not listed");
    };
    assert_eq!(listing.contracts.len(), 2);
    let crate::contracts::contract::Glance::Reads { title, .. } = &listing.contracts[0].glance
    else {
        panic!("{:?}", listing.contracts[0].glance);
    };
    assert_eq!(title, "Kept");
    let crate::contracts::contract::Glance::Invalid { first, .. } = &listing.contracts[1].glance
    else {
        panic!("{:?}", listing.contracts[1].glance);
    };
    assert!(
        first.contains("has the id of the contract in `contracts/order`"),
        "{first}"
    );
}

#[test]
fn evidence_of_a_declared_contract_stands_while_its_code_does() {
    let shop = Shop::new();
    let head = run_git(&shop.repository(), &["rev-parse", "HEAD"]).unwrap();
    let records = json!({ "records": [
        { "for": "no_duplicate_order", "verdict": "conformant", "commit": head.trim(), "test": "a" }
    ] });
    shop.write("specs/quint/order/evidence.json", &records.to_string());
    run_git(&shop.repository(), &["add", "-A"]).unwrap();
    run_git(&shop.repository(), &["commit", "-qm", "evidence"]).unwrap();
    let fresh = || {
        let told = crate::contracts::contract::told(shop.root(), "shop/order", None);
        let crate::contracts::contract::Told::Drawn { contract, .. } = told else {
            panic!("not drawn");
        };
        let drawn = serde_json::to_value(&contract).unwrap();
        drawn["invariants"][0]["records"][0]["fresh"].clone()
    };
    assert_eq!(fresh(), json!({ "is": "fresh" }));
    // Its text is of no commit: only the code it watches makes it stale.
    shop.write(
        "apps/core/src/orders/rules.ts",
        "export const changed = 2;\n",
    );
    assert_eq!(fresh()["is"], "stale");
    // A check of a trace keeps the hash of the text it was judged by.
    let project = crate::contracts::named::Project::of(shop.root());
    let bound = crate::contracts::contract::bound(&project, "shop/order", None).unwrap();
    let now = crate::contracts::contract::hash_named(&project, "order", Some("shop")).unwrap();
    assert_eq!(now, (Some(bound.sha256.clone()), "shop/order".to_owned()));
    assert_eq!(
        crate::contracts::contract::hash_of(&project, &bound.home),
        Some(bound.sha256)
    );
}

#[test]
fn what_cox_inserts_is_read_from_the_cox_folder_whatever_the_ael_folder_holds() {
    let shop = Shop::packaged();
    let repository = shop.repository();
    // The schemas of `.ael/ext/` are still there, and not read.
    assert!(repository.join(".ael/ext/cox.k").is_file());
    let first = shop.ael().read();
    assert_eq!(first.bundle.as_ref().unwrap(), &packaged_bundle());
    let runs = shop.runs();
    assert_eq!(runs.len(), 4, "{runs:#?}");
    let home = shop.root().join("kcl-home/packages");
    assert_eq!(
        runs[2],
        format!("kcl mod metadata --update (lock {})", home.display())
    );
    // Only the files of `.cox/` are given, with where its package is.
    assert_eq!(
        runs[3],
        format!(
            "kcl run order.k _cox_collect.k -E cox={home}/cox_kcl-cox-v0.7.0/kcl/cox --format \
             json --disable_none (lock {home})",
            home = home.display()
        )
    );
    // `kcl` wrote its locks where it ran, and none in the repository.
    assert_eq!(
        run_git(&repository, &["status", "--porcelain"]).unwrap(),
        ""
    );
}

#[test]
fn the_cox_folder_is_read_again_once_it_changed_and_its_package_is_fetched_once() {
    let shop = Shop::packaged();
    let first = shop.ael().read();
    assert_eq!(shop.ael().read().stamp, first.stamp);
    assert_eq!(shop.runs().len(), 4);
    let fetches = || {
        let runs = shop.runs();
        runs.iter()
            .filter(|run| run.contains("mod metadata"))
            .count()
    };
    // A file of `.cox/` is read again with the package where it was.
    shop.write(".cox/more/held.k", "import cox\n# Nothing more.\n");
    let second = shop.ael().read();
    assert_ne!(second.stamp, first.stamp);
    assert_eq!(second.bundle.as_ref().unwrap(), &packaged_bundle());
    let runs = shop.runs();
    assert_eq!(runs.len(), 7, "{runs:#?}");
    assert!(runs[6].starts_with("kcl run more/held.k order.k _cox_collect.k -E cox="));
    assert_eq!(fetches(), 1);
    // Another lock may be of another package: it is fetched anew.
    shop.write(".cox/kcl.mod.lock", "[dependencies]\n");
    let third = shop.ael().read();
    assert_ne!(third.stamp, second.stamp);
    assert_eq!(fetches(), 2);
    // And so once the package is gone from where it was kept.
    std::fs::remove_dir_all(shop.root().join("kcl-home/packages")).unwrap();
    shop.write(".cox/order.k", "import cox\n");
    shop.ael().read().bundle.as_ref().unwrap();
    assert_eq!(fetches(), 3);
}

#[test]
fn a_package_that_is_not_fetched_is_the_reason_nothing_is_read() {
    let shop = Shop::packaged();
    program(
        &shop.root().join("bin/kcl"),
        "#!/bin/sh\necho \"cloning 'https://github.com/tennashi/cox' with tag 'nope'\"\n\
         echo 'error downloading: invalid ref: \"nope\"' >&2\nexit 1\n",
    );
    let read = shop.ael().read();
    let why = read.bundle.as_ref().unwrap_err();
    assert!(
        why[0].starts_with("`kcl mod metadata --update` answered nothing: error downloading"),
        "{why:?}"
    );
}

#[test]
fn a_gap_the_binding_and_the_contract_both_say_is_told_once_as_the_contract_says_it() {
    let reason = "No test covers a printer that prints a slip and loses power before the driver \
                  hears of it.";
    assert!(INSPECTED.contains(reason));
    let read = |reason_now: &str, unverified: Value| {
        let inspected = INSPECTED.replace(reason, reason_now);
        let mut collected: Value = serde_json::from_str(COLLECTED).unwrap();
        collected["cox_bundle"]["contracts"][0]["unverified"] = unverified;
        let bundle = Bundle::of(&inspected, CHECKED, Some(&collected.to_string())).unwrap();
        said(&written(&bundle))["model"]["unverified"].clone()
    };
    let slip = json!({ "kind": "invariant", "id": "slip_printed_once" });
    let power = json!({ "invariant": slip, "says": "Power lost after the print.", "note": "Held.", "gap_id": "G7" });
    let told = json!({ "property": "slip_printed_once", "says": "Power lost after the print.", "note": "Held.", "gap_id": "G7" });
    // The binding's reason names the id of what the contract says.
    let named = "No test covers a power loss after the print (contract gap G7).";
    assert_eq!(read(named, json!([power])), json!([told]));
    // Another id, or the id of another invariant, is another gap.
    let other = "No test covers a power loss after the print (contract gap G70).";
    assert_eq!(
        read(other, json!([power])),
        json!([{ "property": "slip_printed_once", "says": other }, told])
    );
    let of_another = json!({
        "invariant": { "kind": "invariant", "id": "no_duplicate_order" },
        "says": "Two orders at most.",
        "gap_id": "G7",
    });
    assert_eq!(
        read(named, json!([of_another])),
        json!([
            { "property": "slip_printed_once", "says": named },
            { "property": "no_duplicate_order", "says": "Two orders at most.", "gap_id": "G7" },
        ])
    );
    // With no id, the same words are the same gap.
    let same = json!({ "invariant": slip, "says": reason, "note": "Held." });
    assert_eq!(
        read(reason, json!([same])),
        json!([{ "property": "slip_printed_once", "says": reason, "note": "Held." }])
    );
}

#[test]
fn the_name_the_code_gives_a_pair_and_what_the_model_assumes_are_told_of_the_model() {
    let change = |inserted: &mut Value| {
        inserted["contracts"][0]["pairs"][0]["code"] =
            json!({ "name": "PlaceOrder", "kind": "interface" });
        inserted["contracts"][0]["assumptions"] = json!([
            {
                "id": "one-handy",
                "symbols": ["handySends"],
                "says": "One handy sends at a time.",
                "why": "The shop floor has one.",
                "state": "unconfirmed",
                "links": [{ "says": "The only sender.", "quint": [{ "has": "wished" }] }],
            },
            { "id": "printer-stub", "symbols": ["printerPrints"], "state": "substituted" },
            { "id": "bare", "symbols": ["shopAccepts"] },
        ]);
    };
    let model = said(&written(&bundle_with(change)))["model"].clone();
    // As a `contract.json` says them: the kind of the name is its `type`.
    assert_eq!(
        model["pairs"][0]["code"],
        json!({ "name": "PlaceOrder", "type": "interface" })
    );
    let assumptions = model["assumptions"].as_array().unwrap();
    assert_eq!(assumptions.len(), 3);
    assert_eq!(assumptions[0]["id"], "one-handy");
    assert_eq!(assumptions[0]["symbols"], json!(["handySends"]));
    assert_eq!(assumptions[0]["says"], "One handy sends at a time.");
    assert_eq!(assumptions[0]["why"], "The shop floor has one.");
    assert_eq!(assumptions[0]["state"], "unconfirmed");
    assert_eq!(assumptions[0]["links"][0]["quint"], json!(["wished"]));
    assert_eq!(assumptions[1]["state"], "substituted");
    assert_eq!(assumptions[2]["state"], Value::Null);
    // A contract that says neither has neither.
    let plain = said(&written(&bundle()))["model"].clone();
    assert_eq!(plain["pairs"][0]["code"], Value::Null);
    assert_eq!(plain["assumptions"], json!([]));
    // A state the schema has no word for does not read.
    let mut collected: Value = serde_json::from_str(COLLECTED).unwrap();
    collected["cox_bundle"]["contracts"][0]["assumptions"] =
        json!([{ "id": "a", "symbols": ["shopAccepts"], "state": "hoped" }]);
    let why = Bundle::of(INSPECTED, CHECKED, Some(&collected.to_string())).unwrap_err();
    assert!(why[0].contains("`kcl run`"), "{why:?}");

    // And the contract reads with them as any other.
    let shop = Shop::new();
    let mut collected: Value = serde_json::from_str(COLLECTED).unwrap();
    change(&mut collected["cox_bundle"]);
    shop.answers("collected.json", &collected.to_string());
    let told = crate::contracts::contract::told(shop.root(), "shop/order", None);
    assert!(
        matches!(told, crate::contracts::contract::Told::Drawn { .. }),
        "{told:?}"
    );
}

/// Reads the shop's `.cox/` with the real `ael` and `kcl`, named in
/// `COX_AEL_BIN` and `COX_KCL_BIN`, with Cox's package (`kcl/cox`)
/// fetched from a tag of a Git repository made here, as `kcl` fetches
/// it from Cox's own: run it when the package or either program changes.
#[test]
#[ignore = "runs the real ael and kcl"]
fn the_real_programs_read_the_package_from_a_tag_of_a_git_repository() {
    let shop = Shop::packaged();
    let repository = shop.repository();
    std::fs::remove_dir_all(repository.join(".ael/ext")).unwrap();
    std::fs::remove_dir_all(repository.join(".ael/cox")).unwrap();
    let upstream = shop.root().join("upstream");
    let package = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../kcl/cox");
    copy(&package, &upstream.join("kcl/cox"));
    run_git(&upstream, &["init", "-q"]).unwrap();
    run_git(&upstream, &["add", "-A"]).unwrap();
    run_git(&upstream, &["commit", "-qm", "the package"]).unwrap();
    run_git(&upstream, &["tag", "-am", "0.7.0", "kcl-cox-v0.7.0"]).unwrap();
    let module = std::fs::read_to_string(repository.join(".cox/kcl.mod")).unwrap();
    let from = format!("file://{}", upstream.display());
    shop.write(
        ".cox/kcl.mod",
        &module.replace("https://github.com/tennashi/cox", &from),
    );
    std::fs::remove_file(repository.join(".cox/kcl.mod.lock")).unwrap();
    run_git(&repository, &["add", "-A"]).unwrap();
    run_git(&repository, &["commit", "-qm", "from here"]).unwrap();
    let named = |variable: &str| PathBuf::from(std::env::var_os(variable).unwrap());
    let tools = Tools {
        ael: named("COX_AEL_BIN"),
        kcl: Some(named("COX_KCL_BIN")),
        kcl_home: Some(shop.root().join("kcl-home")),
    };
    assert_eq!(
        read::run::read_with(&shop.ael(), &tools).unwrap(),
        packaged_bundle()
    );
    assert_eq!(
        run_git(&repository, &["status", "--porcelain"]).unwrap(),
        ""
    );
    // Once fetched, the package is read with nothing to fetch it from.
    std::fs::remove_dir_all(&upstream).unwrap();
    assert_eq!(
        read::run::read_with(&shop.ael(), &tools).unwrap(),
        packaged_bundle()
    );
    let check = std::process::Command::new(&tools.ael)
        .args(["--no-daemon", "check", "--json"])
        .current_dir(&repository)
        .output()
        .unwrap();
    assert!(
        check.status.success(),
        "{}",
        String::from_utf8_lossy(&check.stdout)
    );
}

#[test]
fn a_system_that_owns_what_its_containers_share_shows_no_folder_on_its_card() {
    let mut bundle = bundle();
    let shop = bundle.components.get_mut("shop").unwrap();
    shop.owns = vec!["packages/**".to_owned(), "apps/core/**".to_owned()];
    let map = super::map::generated(&bundle, &[], &Shown::default());
    assert_eq!(map.nodes["shop"].code, None);
    assert_eq!(map.nodes["shop"].owns, ["packages", "apps/core"]);
    // The core is told from the one of the system's folders it is in.
    let core = bundle.components.get_mut("core").unwrap();
    core.runtime = None;
    let map = super::map::generated(&bundle, &[], &Shown::default());
    assert_eq!(map.nodes["core"].code.as_deref(), Some("src"));
}

#[test]
fn a_runtime_written_as_an_identifier_is_read_as_its_technology_without_where_it_runs() {
    let read = |runtime: &str| super::face::technology(runtime);
    for (runtime, technology) in [
        ("react_spa_in_browser", "React SPA"),
        ("react_single_page_app", "React SPA"),
        ("bun_service_on_cloud_run", "Bun service"),
        ("bun_http_server", "Bun HTTP server"),
        ("bun_container_on_store_device", "Bun container"),
        ("bun_cloud_run_job", "Bun Cloud Run job"),
        ("go_daemon_on_abos", "Go daemon"),
        ("go_cli_on_bench_gateway", "Go CLI"),
        ("go_command_line_tool", "Go CLI"),
        ("postgresql", "PostgreSQL"),
        ("postgresql_on_cloud_sql", "PostgreSQL"),
        ("sqlite", "SQLite"),
        ("gcs", "GCS"),
        ("google_cloud_storage", "GCS"),
        ("local_files", "Local files"),
        ("files_on_disk", "Files"),
        ("file_system", "Files"),
        ("grpc_server", "gRPC server"),
        ("rust_gpui_cef_desktop_app", "Rust GPUI CEF desktop app"),
        ("javascript_progressive_web_app", "JavaScript PWA"),
        ("macos_helper_app", "macOS helper app"),
        ("cloud_storage_bucket", "Cloud Storage bucket"),
        // What starts with the word says no place by it.
        ("in_process_rust_crate", "In process Rust crate"),
    ] {
        assert_eq!(read(runtime), technology, "{runtime}");
    }
}

#[test]
fn a_runtime_a_human_wrote_to_be_read_is_shown_as_it_is() {
    let read = |runtime: &str| super::face::technology(runtime);
    assert_eq!(read("React SPA"), "React SPA");
    assert_eq!(read("Bun HTTP on Cloud Run"), "Bun HTTP on Cloud Run");
    assert_eq!(read("PostgreSQL 16"), "PostgreSQL 16");
    assert_eq!(read("next.js"), "next.js");
}

#[test]
fn owned_files_are_told_from_the_deepest_folder_around_them() {
    let within = |glob, around: &[&'static str]| super::face::within(glob, around.iter().copied());
    assert_eq!(
        within("apps/admin/src/features/auth/**", &["apps/admin/src/**"]),
        "features/auth"
    );
    assert_eq!(
        within("apps/oesd/src/agent/**", &["apps/oesd/**"]),
        "src/agent"
    );
    assert_eq!(
        within("apps/hub/src/main.ts", &["apps/hub/**", "apps/hub/src/**"]),
        "main.ts"
    );
    // A folder of the same name beside it is not around it.
    assert_eq!(
        within("apps/hub-kit/src/**", &["apps/hub/**"]),
        "apps/hub-kit/src"
    );
    assert_eq!(within("apps/hub/**", &["apps/hub/**"]), "apps/hub");
    assert_eq!(within("packages/kit/**/*.ts", &[]), "packages/kit/**/*.ts");
}

/// What the real `kcl`, named in `COX_KCL_BIN`, answers of a module that
/// says `said` with Cox's package (`kcl/cox`) as it is here, and whether
/// it read it.
fn kcl_answers(said: &str) -> (bool, String) {
    let folder = TempDir::new();
    let package = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../kcl/cox");
    let module = format!(
        "[package]\nname = \"kit_cox\"\nedition = \"v0.13.3\"\nversion = \"0.1.0\"\n\n\
         [dependencies]\ncox = {{ path = \"{}\" }}\n",
        package.display()
    );
    std::fs::write(folder.path().join("kcl.mod"), module).unwrap();
    std::fs::write(
        folder.path().join("said.k"),
        format!("import cox\n\n{said}\n"),
    )
    .unwrap();
    let kcl = std::env::var_os("COX_KCL_BIN").unwrap();
    let ran = std::process::Command::new(kcl)
        .args(["run", "--format", "json"])
        .env("KCL_PKG_PATH", folder.path().join("kcl-home"))
        .current_dir(folder.path())
        .output()
        .unwrap();
    let told = [ran.stdout, ran.stderr].concat();
    (
        ran.status.success(),
        String::from_utf8_lossy(&told).into_owned(),
    )
}

/// Reads a role `library` with the real `kcl`, named in `COX_KCL_BIN`,
/// against Cox's package (`kcl/cox`) as it is here: one that says where
/// it runs is refused, by the package's own check. Run it when the
/// package or `kcl` changes.
#[test]
#[ignore = "runs the real kcl"]
fn the_real_kcl_reads_a_library_and_refuses_one_that_says_a_place() {
    let run = |said: &str| {
        kcl_answers(&format!(
            "role = cox.C4Role(cox.component(\"kit\")) {{ {said} }}"
        ))
    };
    let (read, told) = run("role = \"library\"");
    assert!(read, "{told}");
    let said: Value = serde_json::from_str(&told).unwrap();
    assert_eq!(said["role"]["role"], "library");
    for place in [
        "place = \"mac\", place_name = \"Mac\"",
        "runs_on = \"the Mac\"",
    ] {
        let (read, told) = run(&format!("role = \"library\", {place}"));
        assert!(!read, "{told}");
        assert!(
            told.contains("a library runs where each container that links it runs"),
            "{told}"
        );
    }
}

/// Reads an action that says the code it enters with the real `kcl`,
/// named in `COX_KCL_BIN`: run it when the package or `kcl` changes.
#[test]
#[ignore = "runs the real kcl"]
fn the_real_kcl_reads_the_code_an_action_enters() {
    let (read, told) = kcl_answers(
        "sends = cox.QuintMove { from = \"till\", code = [cox.CodePlace { code = \"src/send.ts\", \
         has = \"send\" }, cox.CodePlace { code = \"src/take.ts\", has = \"take\" }] }",
    );
    assert!(read, "{told}");
    let said: Value = serde_json::from_str(&told).unwrap();
    let files = said["sends"]["code"].as_array().unwrap().iter();
    let files: Vec<&Value> = files.map(|place| &place["code"]).collect();
    assert_eq!(files, ["src/send.ts", "src/take.ts"]);
    let (read, told) = kcl_answers("crash = cox.QuintMove { code = [] }");
    assert!(read, "{told}");
    let said: Value = serde_json::from_str(&told).unwrap();
    assert_eq!(said["crash"]["code"], json!([]));
}
