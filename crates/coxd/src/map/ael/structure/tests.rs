//! The drift of small systems, and the grain of their code, told as
//! `ael` would answer of them, against code laid out here as an index
//! would tell it.

use cox_map::generate::{File, Reference, Structure};
use cox_map::generated::found::{Counted, Drift, DriftKind, Grain, GrainKind};
use cox_map::generated::{Generated, Type};
use serde_json::{Value, json};

use super::{PARTS_MOST, TYPES_MOST, declared, found};
use crate::map::ael::Shown;
use crate::map::ael::read::Bundle;

const CHECKED: &str = r#"{ "diagnostics": [] }"#;

/// What `ael inspect` answers of the component `id` inside `parent`,
/// which says `uses` of each of `uses` and owns `owns`.
fn component(id: &str, parent: Option<&str>, uses: &[&str], owns: &[&str]) -> Value {
    let key = |id: &str| json!({ "kind": "component", "id": id });
    let uses: Vec<Value> = (uses.iter())
        .map(|target| json!({ "target": key(target) }))
        .collect();
    json!({
        "entity": {
            "key": key(id),
            "title": titled(id),
            "body": { "Component": { "parent": parent.map(key), "external": false, "uses": uses } },
        },
        "impl_binding": { "owns": owns },
    })
}

/// The title of the component `id`: its id, but of the jobs, which have
/// a title of their own.
fn titled(id: &str) -> &str {
    match id {
        "jobs" => "Jobs",
        id => id,
    }
}

/// A system as it is said, and the code of its repository: its files,
/// what they name, and its types, each with who owns it, its module and
/// its file.

#[derive(Default)]
struct Said {
    components: Vec<Value>,
    inserted: Value,
    files: Vec<File>,
    references: Vec<Reference>,
    types: Vec<(&'static str, &'static str, &'static str)>,
}

impl Said {
    /// The app: a server, with an api and jobs inside it, beside a
    /// site; the api uses the jobs.
    fn app() -> Self {
        let mut said = Self::default();
        said.say("app", None, &[], &["crates/shared/**"]);
        said.say("server", Some("app"), &[], &["crates/server/**"]);
        let api = ["crates/server/src/api/**", "crates/server/src/api.rs"];
        said.say("api", Some("server"), &["jobs"], &api);
        said.say("jobs", Some("server"), &[], &["crates/server/src/jobs/**"]);
        said.say("site", Some("app"), &[], &["site/**"]);
        said.rust("crates/shared/src/lib.rs", "shared");
        said.rust("crates/server/src/lib.rs", "server");
        said.rust("crates/server/src/main.rs", "server/bin/server");
        said.rust("crates/server/src/api.rs", "server/api");
        said.rust("crates/server/src/api/routes.rs", "server/api/routes");
        said.rust("crates/server/src/jobs/mod.rs", "server/jobs");
        said
    }

    fn say(&mut self, id: &str, parent: Option<&str>, uses: &[&str], owns: &[&str]) {
        self.components.push(component(id, parent, uses, owns));
    }

    fn file(&mut self, path: &str, indexer: &str, package: &str, module: &[&str]) {
        self.files.push(File {
            path: path.to_owned(),
            indexer: indexer.to_owned(),
            package: package.to_owned(),
            module: module.iter().map(|part| (*part).to_owned()).collect(),
            test: false,
        });
    }

    /// A file of Rust, of the module `module`, whose first part is its
    /// package.
    fn rust(&mut self, path: &str, module: &str) {
        let parts: Vec<&str> = module.split('/').collect();
        self.file(path, "rust-analyzer", parts[0], &parts);
    }

    /// Has the code of the file at `from` name that of the file at `to`.
    fn names(&mut self, from: &str, to: &str) {
        let at = |path: &str| {
            let at = self.files.iter().position(|file| file.path == path);
            at.unwrap_or_else(|| panic!("no file {path}"))
        };
        self.references.push(Reference {
            from: at(from),
            to: at(to),
            count: 2,
            line: 7,
            within: "run".to_owned(),
            name: "Queue".to_owned(),
        });
    }

    fn bundle(&self) -> Bundle {
        let inspected = json!({ "matches": self.components }).to_string();
        let inserted = match &self.inserted {
            Value::Null => json!({}),
            inserted => inserted.clone(),
        };
        let collected = json!({ "cox_bundle": inserted }).to_string();
        Bundle::of(&inspected, CHECKED, Some(&collected)).unwrap()
    }

    /// The drift of the map, but what the check of the specification
    /// found, and the grain of its code.
    fn found(&self) -> (Vec<Drift>, Vec<Grain>) {
        let bundle = self.bundle();
        let files: Vec<String> = self.files.iter().map(|file| file.path.clone()).collect();
        let mut map: Generated =
            crate::map::ael::map::generated(&bundle, &files, &Shown::default());
        for (at, (owner, module, file)) in self.types.iter().enumerate() {
            let id = format!("{module}/T{at}");
            let ty = Type {
                id: id.clone(),
                name: format!("T{at}"),
                module: (*module).to_owned(),
                owner: (*owner).to_owned(),
                kind: "struct".to_owned(),
                file: (*file).to_owned(),
                line: at + 1,
                doc: String::new(),
                fields: Vec::new(),
                functions: Vec::new(),
                uses: Vec::new(),
            };
            map.types.insert(id, ty);
        }
        let structure = Structure {
            files: self.files.clone(),
            references: self.references.clone(),
        };
        found(&bundle, &map, &structure)
    }

    fn drift(&self) -> Vec<Drift> {
        self.found().0
    }

    fn grain(&self) -> Vec<Grain> {
        self.found().1
    }

    /// The ids of all that is found, the drift first.
    fn ids(&self) -> Vec<String> {
        let (drift, grain) = self.found();
        let drift = drift.into_iter().map(|drift| drift.id);
        drift
            .chain(grain.into_iter().map(|grain| grain.id))
            .collect()
    }
}

#[test]
fn code_laid_out_as_the_map_tells_has_no_drift() {
    let mut said = Said::app();
    // The api's own tree, a file above a folder, and what all share.
    said.names(
        "crates/server/src/api/routes.rs",
        "crates/server/src/api.rs",
    );
    said.names("crates/server/src/api.rs", "crates/shared/src/lib.rs");
    said.names("crates/server/src/api.rs", "crates/server/src/jobs/mod.rs");
    assert_eq!(said.ids(), Vec::<String>::new());
}

#[test]
fn a_module_a_box_with_components_owns_itself_is_in_no_box() {
    let mut said = Said::app();
    said.rust("crates/server/src/util.rs", "server/util");
    said.rust("crates/server/src/util/text.rs", "server/util/text");
    said.rust("crates/server/src/clock.rs", "server/clock");
    said.rust("crates/server/build.rs", "server/custom-build");
    let found = said.drift();
    assert_eq!(found.len(), 1, "{found:?}");
    assert_eq!(found[0].id, "unmapped-submodule:server");
    let counted = |name: &str, count| Counted {
        name: name.to_owned(),
        count,
    };
    assert_eq!(
        found[0].kind,
        DriftKind::UnmappedSubmodule {
            modules: vec![counted("server/clock", 1), counted("server/util", 2)],
        }
    );
    assert_eq!(found[0].nodes, ["server"]);
    let text = &found[0].text;
    assert_eq!(
        text,
        "`server` owns 2 modules itself that no component inside it owns, so its level shows \
         them in no box: `server/clock`, `server/util` (2 files). Declare a component inside \
         `server` for each, or have one that is there own it"
    );
    let at: Vec<&str> = found[0].at.iter().map(|at| at.file.as_str()).collect();
    assert_eq!(
        at,
        ["crates/server/src/clock.rs", "crates/server/src/util.rs"]
    );
}

#[test]
fn a_package_no_component_inside_a_box_owns_code_of_is_in_no_box_whole() {
    let mut said = Said::app();
    said.say(
        "desk",
        Some("app"),
        &[],
        &["crates/desk/**", "crates/gl/**"],
    );
    said.say("panes", Some("desk"), &[], &["crates/desk/src/panes/**"]);
    said.rust("crates/desk/src/lib.rs", "desk");
    said.rust("crates/desk/src/panes/mod.rs", "desk/panes");
    said.rust("crates/gl/src/lib.rs", "gl");
    said.rust("crates/gl/src/draw.rs", "gl/draw");
    let found = said.drift();
    assert_eq!(found.len(), 1, "{found:?}");
    assert_eq!(found[0].id, "unmapped-submodule:desk");
    assert_eq!(
        found[0].text,
        "`desk` owns 1 module itself that no component inside it owns, so its level shows it \
         in no box: `gl`. Declare a component inside `desk` for it, or have one that is \
         there own it"
    );
    let at: Vec<&str> = found[0].at.iter().map(|at| at.file.as_str()).collect();
    assert_eq!(at, ["crates/gl/src/draw.rs"]);
}

#[test]
fn a_box_owns_the_entry_points_of_a_package_all_its_components_are_outside_of() {
    let mut said = Said::app();
    said.say("desk", Some("app"), &[], &["crates/desk/**"]);
    said.say("panes", Some("desk"), &[], &["crates/panes/**"]);
    said.rust("crates/desk/src/lib.rs", "desk");
    said.rust("crates/desk/src/main.rs", "desk/bin/desk");
    said.rust("crates/desk/build.rs", "desk/custom-build");
    said.rust("crates/panes/src/lib.rs", "panes");
    assert_eq!(said.ids(), Vec::<String>::new());
}

#[test]
fn an_entry_point_is_told_by_where_it_is_and_not_by_its_name_alone() {
    let mut said = Said::app();
    // A target's own modules, and modules named as an entry point is.
    said.rust("crates/server/src/cli.rs", "server/bin/server/cli");
    said.rust("crates/server/src/main.rs", "server/main");
    said.rust("crates/server/src/api/bin/x.rs", "server/api/bin/x");
    let found = said.drift();
    assert_eq!(found.len(), 1, "{found:?}");
    assert!(
        found[0]
            .text
            .contains("shows them in no box: `server/bin/server/cli`, `server/main`."),
        "{}",
        found[0].text
    );

    // Where each file is a module, the file a folder is entered by.
    let mut said = Said::app();
    let ts = |said: &mut Said, path: &str| {
        let parts: Vec<&str> = path.split(['/', '.']).collect();
        said.file(path, "scip-typescript", "site", &parts);
    };
    said.say("cart", Some("site"), &[], &["site/src/cart/**"]);
    ts(&mut said, "site/src/cart/total.ts");
    ts(&mut said, "site/src/index.ts");
    assert_eq!(said.ids(), Vec::<String>::new());
    ts(&mut said, "site/src/lib/index.ts");
    ts(&mut said, "site/src/index/menu.ts");
    let found = said.drift();
    assert_eq!(found.len(), 1, "{found:?}");
    assert!(
        found[0].text.contains("`site/src/index`, `site/src/lib`."),
        "{}",
        found[0].text
    );
}

#[test]
fn the_system_owns_what_all_inside_it_share() {
    let mut said = Said::app();
    said.rust("crates/shared/src/text.rs", "shared/text");
    said.rust("crates/shared/src/time.rs", "shared/time");
    assert_eq!(said.ids(), Vec::<String>::new());
}

#[test]
fn a_component_of_several_trees_of_modules_is_mixed() {
    let mut said = Said::app();
    let owns = [
        "crates/server/src/queue/**",
        "crates/server/src/queue.rs",
        "crates/server/src/clock.rs",
    ];
    said.say("work", Some("server"), &[], &owns);
    said.rust("crates/server/src/queue.rs", "server/queue");
    said.rust("crates/server/src/queue/retry.rs", "server/queue/retry");
    said.rust("crates/server/src/clock.rs", "server/clock");
    let found = said.drift();
    assert_eq!(found.len(), 1, "{found:?}");
    assert_eq!(found[0].id, "mixed-modules:work");
    let counted = |name: &str, count| Counted {
        name: name.to_owned(),
        count,
    };
    assert_eq!(
        found[0].kind,
        DriftKind::MixedModules {
            trees: vec![counted("server/clock", 1), counted("server/queue", 2)],
        }
    );
    assert_eq!(
        found[0].text,
        "`work` owns 2 module trees that are apart: `server/clock`, `server/queue` (2 files). \
         Declare a component for each, or gather them under one module in the code"
    );
    let at: Vec<&str> = found[0].at.iter().map(|at| at.file.as_str()).collect();
    assert_eq!(
        at,
        ["crates/server/src/clock.rs", "crates/server/src/queue.rs"]
    );
}

#[test]
fn a_root_beside_modules_others_own_modules_beside_is_no_tree_of_its_own() {
    let mut said = Said::app();
    let owns = [
        "crates/desk/src/lib.rs",
        "crates/desk/src/panes/**",
        "crates/desk/src/keys.rs",
    ];
    said.say("desk", Some("app"), &[], &owns);
    said.say("paint", Some("app"), &[], &["crates/desk/src/paint/**"]);
    said.rust("crates/desk/src/lib.rs", "desk");
    said.rust("crates/desk/src/panes/mod.rs", "desk/panes");
    said.rust("crates/desk/src/paint/mod.rs", "desk/paint");
    // The root and one module beside those of another are one tree.
    assert_eq!(said.ids(), Vec::<String>::new());
    said.rust("crates/desk/src/keys.rs", "desk/keys");
    let found = said.drift();
    assert_eq!(found.len(), 1, "{found:?}");
    assert_eq!(found[0].id, "mixed-modules:desk");
    assert!(
        found[0]
            .text
            .contains("2 module trees that are apart: `desk/keys`, `desk/panes`."),
        "{}",
        found[0].text
    );
}

#[test]
fn code_no_component_owns_is_no_other_components() {
    let mut said = Said::app();
    said.say("pages", Some("app"), &[], &["web/a/**", "web/b.ts"]);
    for path in ["web/a/one.ts", "web/b.ts", "web/unowned.ts"] {
        let parts: Vec<&str> = path.split(['/', '.']).collect();
        said.file(path, "scip-typescript", "web", &parts);
    }
    assert_eq!(said.ids(), Vec::<String>::new());
}

#[test]
fn a_component_mixed_in_two_languages_is_told_once() {
    let mut said = Said::app();
    let owns = ["crates/a/**", "crates/b/**", "web/a/**", "web/b/**"];
    said.say("kit", Some("app"), &[], &owns);
    said.say("rest", Some("app"), &[], &["web/c/**"]);
    said.rust("crates/a/src/lib.rs", "a");
    said.rust("crates/b/src/lib.rs", "b");
    for path in ["web/a/one.ts", "web/b/one.ts", "web/c/one.ts"] {
        let parts: Vec<&str> = path.split(['/', '.']).collect();
        said.file(path, "scip-typescript", "web", &parts);
    }
    let found = said.drift();
    assert_eq!(found.len(), 1, "{found:?}");
    assert_eq!(found[0].id, "mixed-modules:kit");
    assert!(
        found[0]
            .text
            .contains("4 module trees that are apart: `a`, `b`, `web/a`, `web/b`."),
        "{}",
        found[0].text
    );
}

#[test]
fn a_file_of_tests_is_of_no_module() {
    let mut said = Said::app();
    said.rust("crates/server/src/tests.rs", "server/tests");
    said.rust("crates/server/src/jobs/tests.rs", "server/jobs/tests");
    for file in said.files.iter_mut().rev().take(2) {
        file.test = true;
    }
    said.names(
        "crates/server/src/jobs/tests.rs",
        "crates/server/src/api.rs",
    );
    assert_eq!(said.ids(), Vec::<String>::new());
}

#[test]
fn a_folder_that_is_a_components_alone_is_one_tree_in_any_language() {
    let mut said = Said::app();
    // TypeScript, where each file is a module under its folders, and
    // none stands for the folder.
    let ts = |said: &mut Said, path: &str| {
        let parts: Vec<&str> = path.split(['/', '.']).collect();
        said.file(path, "scip-typescript", "site", &parts);
    };
    ts(&mut said, "site/src/cart.ts");
    ts(&mut said, "site/src/menu.ts");
    ts(&mut said, "site/src/menu/item.ts");
    // Go, where the files of a folder are one package.
    said.say("tools", Some("app"), &[], &["tools/**"]);
    said.file("tools/lint/a.go", "scip-go", "m", &["m", "tools", "lint"]);
    said.file("tools/lint/b.go", "scip-go", "m", &["m", "tools", "lint"]);
    assert_eq!(said.ids(), Vec::<String>::new());

    // Two of those folders in one component are two trees.
    said.say("pages", Some("app"), &[], &["web/a/**", "web/b/**"]);
    said.say("rest", Some("app"), &[], &["web/c/**"]);
    ts(&mut said, "web/a/one.ts");
    ts(&mut said, "web/a/two.ts");
    ts(&mut said, "web/b/one.ts");
    ts(&mut said, "web/c/one.ts");
    assert_eq!(said.ids(), ["mixed-modules:pages"]);
    assert!(said.drift()[0].text.contains("`web/a` (2 files), `web/b`"));
}

#[test]
fn a_component_of_several_packages_of_one_language_is_mixed() {
    let mut said = Said::app();
    said.say("kit", Some("app"), &[], &["crates/a/**", "crates/b/**"]);
    said.rust("crates/a/src/lib.rs", "a");
    said.rust("crates/a/src/x.rs", "a/x");
    said.rust("crates/b/src/lib.rs", "b");
    // A package of another language beside one is no second tree.
    said.file("site/src/index.ts", "scip-typescript", "site", &["site"]);
    said.rust("site/build/src/lib.rs", "site-build");
    let found = said.drift();
    assert_eq!(found.len(), 1, "{found:?}");
    assert_eq!(found[0].id, "mixed-modules:kit");
    assert!(
        found[0].text.contains("`a` (2 files), `b`"),
        "{}",
        found[0].text
    );
}

#[test]
fn a_level_of_more_components_than_are_read_at_a_glance_is_grain_and_no_drift() {
    let mut said = Said::app();
    let ids: Vec<String> = (0..PARTS_MOST - 2).map(|at| format!("part_{at}")).collect();
    for id in &ids {
        said.say(id, Some("server"), &[], &[]);
    }
    assert_eq!(said.ids(), Vec::<String>::new(), "as many as are read");
    said.say("one_more", Some("server"), &[], &[]);
    let (drift, found) = said.found();
    assert_eq!(drift, [], "`.ael/` shows the code as it is");
    assert_eq!(found.len(), 1, "{found:?}");
    assert_eq!(found[0].id, "crowded-level:server");
    assert_eq!(
        found[0].kind,
        GrainKind::CrowdedLevel {
            parts: 16,
            most: PARTS_MOST
        }
    );
    assert_eq!(found[0].nodes, ["server"]);
    assert_eq!(
        found[0].text,
        "`server` shows 16 components on one level, more than the 15 read at a glance. \
         `.ael/` shows the code as it is: the modules right under it are flat. Gather some \
         under a module of their own in the code, then declare that module as a component \
         around theirs"
    );
    // The root and the entry point of the box, which the modules are
    // right under.
    let at: Vec<(&str, usize)> = (found[0].at.iter())
        .map(|at| (at.file.as_str(), at.line))
        .collect();
    assert_eq!(
        at,
        [
            ("crates/server/src/lib.rs", 1),
            ("crates/server/src/main.rs", 1)
        ]
    );
}

#[test]
fn a_crowded_level_of_a_box_that_owns_no_code_itself_has_no_place() {
    let mut said = Said::app();
    said.say("desk", Some("app"), &[], &[]);
    for at in 0..=PARTS_MOST {
        said.say(&format!("pane_{at}"), Some("desk"), &[], &[]);
    }
    let found = said.grain();
    assert_eq!(found.len(), 1, "{found:?}");
    assert_eq!(found[0].id, "crowded-level:desk");
    assert_eq!(found[0].at, []);
}

#[test]
fn a_library_counts_in_the_level_of_each_box_that_holds_it() {
    let mut said = Said::app();
    said.say("kit", Some("app"), &[], &["crates/kit/**"]);
    said.inserted = json!({ "c4_roles": [
        { "target": { "kind": "component", "id": "kit" }, "role": "library" },
    ] });
    for at in 0..PARTS_MOST - 2 {
        said.say(&format!("part_{at}"), Some("server"), &[], &[]);
    }
    assert_eq!(said.ids(), Vec::<String>::new());
    said.say("user", Some("server"), &["kit"], &[]);
    said.say("other", Some("site"), &["kit"], &[]);
    said.components.remove(1);
    said.say("server", Some("app"), &[], &["crates/server/**"]);
    assert_eq!(said.ids(), ["crowded-level:server"]);
    assert!(said.grain()[0].text.contains("shows 17 components"));
}

const RUN: &str = "crates/server/src/jobs/run.rs";
const RETRY: &str = "crates/server/src/jobs/run/retry.rs";

#[test]
fn a_leaf_of_more_types_than_are_read_all_in_one_module_is_grain_and_no_drift() {
    let mut said = Said::app();
    said.types = vec![("jobs", "server/jobs/run", RUN); TYPES_MOST];
    // A box with components inside it opens on those, not on its types.
    let own = ("server", "server", "crates/server/src/lib.rs");
    said.types.extend(vec![own; TYPES_MOST + 5]);
    assert_eq!(said.ids(), Vec::<String>::new());
    // One module in two files, as where a file is no module.
    said.types.extend([("jobs", "server/jobs/run", RETRY); 3]);
    let (drift, found) = said.found();
    assert_eq!(drift, [], "there is nothing for `.ael/` to follow");
    assert_eq!(found.len(), 1, "{found:?}");
    assert_eq!(found[0].id, "large-module:jobs");
    assert_eq!(
        found[0].kind,
        GrainKind::LargeModule {
            types: 28,
            most: TYPES_MOST,
            module: "server/jobs/run".to_owned(),
        }
    );
    assert_eq!(found[0].nodes, ["jobs"]);
    assert_eq!(
        found[0].text,
        "Jobs (`jobs`) has 28 types in one module, `server/jobs/run`, more than the 25 a box \
         shows at a glance. `.ael/` shows the code as it is: the module is large. Split it \
         into submodules in the code, then declare a component for each"
    );
    // The file with most of the types first, each at its first type.
    let at: Vec<(&str, usize)> = (found[0].at.iter())
        .map(|at| (at.file.as_str(), at.line))
        .collect();
    assert_eq!(at, [(RUN, 1), (RETRY, 2 * TYPES_MOST + 6)]);
}

#[test]
fn a_leaf_of_more_types_than_are_read_over_several_modules_is_unsplit() {
    let mut said = Said::app();
    said.types = vec![("jobs", "server/jobs", "crates/server/src/jobs/mod.rs"); 3];
    said.types
        .extend(vec![("jobs", "server/jobs/run", RUN); TYPES_MOST]);
    let (found, grain) = said.found();
    assert_eq!(grain, [], "the code is split, and `.ael/` does not follow");
    assert_eq!(found.len(), 1, "{found:?}");
    assert_eq!(found[0].id, "unsplit-submodules:jobs");
    let counted = |name: &str, count| Counted {
        name: name.to_owned(),
        count,
    };
    assert_eq!(
        found[0].kind,
        DriftKind::UnsplitSubmodules {
            types: 28,
            most: TYPES_MOST,
            modules: vec![counted("server/jobs/run", 25), counted("server/jobs", 3)],
        }
    );
    assert_eq!(found[0].nodes, ["jobs"]);
    assert_eq!(
        found[0].text,
        "Jobs (`jobs`) has 28 types over 2 modules, more than the 25 a box shows at a \
         glance, and no components inside it: `server/jobs/run` (25), `server/jobs` (3). \
         Declare a component inside `jobs` for each module"
    );
    // Each module at its first type, the module with most first.
    let at: Vec<(&str, usize)> = (found[0].at.iter())
        .map(|at| (at.file.as_str(), at.line))
        .collect();
    assert_eq!(at, [(RUN, 4), ("crates/server/src/jobs/mod.rs", 1)]);
}

#[test]
fn code_that_names_the_code_of_a_component_no_line_is_said_to_is_a_dependency() {
    let mut said = Said::app();
    said.rust("site/src/lib.rs", "site");
    // Against the line the api says to the jobs, and across containers.
    said.names("crates/server/src/jobs/mod.rs", "crates/server/src/api.rs");
    said.names(
        "crates/server/src/jobs/mod.rs",
        "crates/server/src/api/routes.rs",
    );
    said.names("site/src/lib.rs", "crates/server/src/jobs/mod.rs");
    // A box's own code and what is inside it name each other freely.
    said.names("crates/server/src/main.rs", "crates/server/src/jobs/mod.rs");
    said.names("crates/server/src/jobs/mod.rs", "crates/server/src/lib.rs");
    let found = said.drift();
    let ids: Vec<&str> = found.iter().map(|drift| drift.id.as_str()).collect();
    assert_eq!(
        ids,
        [
            "undeclared-dependency:jobs->api",
            "undeclared-dependency:site->jobs"
        ]
    );
    assert_eq!(
        found[0].kind,
        DriftKind::UndeclaredDependency {
            from: "jobs".to_owned(),
            to: "api".to_owned(),
            times: 4,
            files: 1,
            first: "Queue".to_owned(),
        }
    );
    assert_eq!(found[0].nodes, ["jobs", "api"]);
    assert_eq!(
        found[0].text,
        "the code of Jobs (`jobs`) uses the code of `api`, 4 times in 1 file, first `Queue`, \
         and `.ael/` has no line from `jobs` to `api`. Add `uses` of `api` to `jobs`, or take \
         the dependency out of the code"
    );
    let site = &found[0].at[0];
    assert_eq!(
        (site.file.as_str(), site.line, site.within.as_str()),
        ("crates/server/src/jobs/mod.rs", 7, "run")
    );
}

#[test]
fn a_line_said_between_the_boxes_around_two_components_is_theirs_too() {
    let mut said = Said::app();
    said.rust("site/src/lib.rs", "site");
    said.names("site/src/lib.rs", "crates/server/src/jobs/mod.rs");
    said.components.pop();
    said.say("site", Some("app"), &["server"], &["site/**"]);
    assert_eq!(said.ids(), Vec::<String>::new());
}

#[test]
fn a_boundary_is_a_line_for_the_code_of_either_end() {
    let mut said = Said::app();
    said.rust("site/src/lib.rs", "site");
    said.names("crates/server/src/jobs/mod.rs", "site/src/lib.rs");
    assert_eq!(said.ids(), ["undeclared-dependency:jobs->site"]);
    said.components.push(json!({
        "entity": { "key": { "kind": "interface", "id": "wire" }, "title": "Wire" },
    }));
    said.inserted = json!({ "boundaries": [{
        "target": { "kind": "interface", "id": "wire" },
        "from_comp": { "kind": "component", "id": "site" },
        "to_comp": { "kind": "component", "id": "jobs" },
        "direction": "one_way",
        "sync": "sync",
        "irreversible": false,
    }] });
    assert_eq!(said.ids(), Vec::<String>::new());
}

#[test]
fn a_uses_that_goes_by_a_boundary_of_others_is_still_a_line() {
    let mut said = Said::app();
    said.rust("site/src/lib.rs", "site");
    said.names("site/src/lib.rs", "crates/server/src/jobs/mod.rs");
    said.components.pop();
    let key = |kind: &str, id: &str| json!({ "kind": kind, "id": id });
    let mut site = component("site", Some("app"), &[], &["site/**"]);
    site["entity"]["body"]["Component"]["uses"] = json!([
        { "target": key("component", "jobs"), "via": [key("interface", "wire")] },
    ]);
    said.components.push(site);
    said.components.push(json!({
        "entity": { "key": key("interface", "wire"), "title": "Wire" },
    }));
    // The map draws the boundary in place of the `uses` it tells.
    said.inserted = json!({ "boundaries": [{
        "target": key("interface", "wire"),
        "from_comp": key("component", "jobs"),
        "to_comp": key("component", "site"),
        "direction": "one_way",
        "sync": "sync",
        "irreversible": false,
    }] });
    assert_eq!(said.ids(), Vec::<String>::new());
    assert_eq!(
        declared(&said.bundle()),
        [("api", "jobs"), ("jobs", "site"), ("site", "jobs")]
    );
}

#[test]
fn an_interface_is_a_line_from_each_that_consumes_it_to_each_that_implements_it() {
    let mut said = Said::app();
    said.rust("site/src/lib.rs", "site");
    said.names("site/src/lib.rs", "crates/server/src/jobs/mod.rs");
    said.names("crates/server/src/jobs/mod.rs", "site/src/lib.rs");
    let wire = json!([{ "kind": "interface", "id": "wire" }]);
    said.components[3]["entity"]["body"]["Component"]["implements"] = wire.clone();
    said.components[4]["entity"]["body"]["Component"]["consumes"] = wire;
    said.components.push(json!({
        "entity": { "key": { "kind": "interface", "id": "wire" }, "title": "Wire" },
    }));
    assert_eq!(said.ids(), ["undeclared-dependency:jobs->site"]);
}

#[test]
fn a_line_said_to_the_box_a_component_is_inside_of_is_none_to_the_others_there() {
    let mut said = Said::app();
    said.names("crates/server/src/jobs/mod.rs", "crates/server/src/api.rs");
    said.components.remove(3);
    let jobs = ["crates/server/src/jobs/**"];
    said.say("jobs", Some("server"), &["server"], &jobs);
    assert_eq!(said.ids(), ["undeclared-dependency:jobs->api"]);
    assert_eq!(declared(&said.bundle()), [("api", "jobs")]);
}

#[test]
fn a_shell_is_told_the_drift_and_the_grain_each_under_its_head() {
    let mut said = Said::app();
    said.rust("site/src/lib.rs", "site");
    said.names("site/src/lib.rs", "crates/server/src/jobs/mod.rs");
    said.types = vec![("jobs", "server/jobs/run", RUN); TYPES_MOST + 1];
    let (drift, grain) = said.found();
    assert_eq!(
        super::shell::told(&drift, &grain),
        "Drift: 1\n\
         undeclared-dependency: 1\n\
         \n\
         undeclared-dependency:site->jobs\n  \
         the code of `site` uses the code of Jobs (`jobs`), 2 times in 1 file, first `Queue`, \
         and `.ael/` has no line from `site` to `jobs`. Add `uses` of `jobs` to `site`, or \
         take the dependency out of the code\n  \
         site/src/lib.rs:7 run\n\
         \n\
         Code grain: 1\n\
         large-module: 1\n\
         \n\
         large-module:jobs\n  \
         Jobs (`jobs`) has 26 types in one module, `server/jobs/run`, more than the 25 a box \
         shows at a glance. `.ael/` shows the code as it is: the module is large. Split it \
         into submodules in the code, then declare a component for each\n  \
         crates/server/src/jobs/run.rs:1"
    );
    assert_eq!(super::shell::told(&[], &[]), "Drift: 0\n\nCode grain: 0");
}
