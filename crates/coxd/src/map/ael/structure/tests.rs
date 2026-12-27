//! The drift of small systems, told as `ael` would answer of them,
//! against code laid out here as an index would tell it.

use cox_editor::map::generate::{File, Reference, Structure};
use cox_editor::map::generated::{Drift, DriftKind, Generated, Type};
use serde_json::{Value, json};

use super::{PARTS_MOST, TYPES_MOST, declared, drift};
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
            "title": id,
            "body": { "Component": { "parent": parent.map(key), "external": false, "uses": uses } },
        },
        "impl_binding": { "owns": owns },
    })
}

/// A system as it is said, and the code of its repository.
#[derive(Default)]
struct Said {
    components: Vec<Value>,
    inserted: Value,
    files: Vec<File>,
    references: Vec<Reference>,
    types: Vec<(&'static str, &'static str)>,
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
    /// found.
    fn drift(&self) -> Vec<Drift> {
        let bundle = self.bundle();
        let files: Vec<String> = self.files.iter().map(|file| file.path.clone()).collect();
        let mut map: Generated =
            crate::map::ael::map::generated(&bundle, &files, &Shown::default());
        for (at, (owner, module)) in self.types.iter().enumerate() {
            let id = format!("{module}/T{at}");
            let ty = Type {
                id: id.clone(),
                name: format!("T{at}"),
                module: (*module).to_owned(),
                owner: (*owner).to_owned(),
                kind: "struct".to_owned(),
                file: String::new(),
                line: 1,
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
        drift(&bundle, &map, &structure)
    }

    fn ids(&self) -> Vec<String> {
        self.drift().into_iter().map(|drift| drift.id).collect()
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
    assert_eq!(found[0].kind, DriftKind::UnmappedSubmodule);
    assert_eq!(found[0].nodes, ["server"]);
    let text = &found[0].text;
    assert!(text.contains("2 modules"), "{text}");
    assert!(
        text.contains("`server/clock`, `server/util` (2 files)"),
        "{text}"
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
    assert!(found[0].text.contains("1 module"), "{}", found[0].text);
    assert!(found[0].text.contains("`gl`. A box"), "{}", found[0].text);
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
            .contains("2 modules itself, which none of them owns, so no box of its level shows it: `server/bin/server/cli`, `server/main`."),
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
    assert_eq!(found[0].kind, DriftKind::MixedModules);
    let text = &found[0].text;
    assert!(text.contains("2 trees"), "{text}");
    assert!(
        text.contains("`server/clock`, `server/queue` (2 files)"),
        "{text}"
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
            .contains("2 trees of modules that are apart: `desk/keys`, `desk/panes`."),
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
            .contains("4 trees of modules that are apart: `a`, `b`, `web/a`, `web/b`."),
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
fn a_level_of_more_components_than_are_read_at_a_glance_is_crowded() {
    let mut said = Said::app();
    let ids: Vec<String> = (0..PARTS_MOST - 2).map(|at| format!("part_{at}")).collect();
    for id in &ids {
        said.say(id, Some("server"), &[], &[]);
    }
    assert_eq!(said.ids(), Vec::<String>::new(), "as many as are read");
    said.say("one_more", Some("server"), &[], &[]);
    let found = said.drift();
    assert_eq!(found.len(), 1, "{found:?}");
    assert_eq!(found[0].id, "crowded-level:server");
    assert_eq!(found[0].kind, DriftKind::CrowdedLevel);
    assert!(found[0].text.contains("opens on 16 components"));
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
    assert!(said.drift()[0].text.contains("opens on 17 components"));
}

#[test]
fn a_component_with_none_inside_it_of_more_types_than_are_read_is_large() {
    let mut said = Said::app();
    said.types = vec![("jobs", "server/jobs/run"); TYPES_MOST];
    // A box with components inside it opens on those, not on its types.
    said.types
        .extend(vec![("server", "server"); TYPES_MOST + 5]);
    assert_eq!(said.ids(), Vec::<String>::new());
    said.types.extend([("jobs", "server/jobs"); 3]);
    let found = said.drift();
    assert_eq!(found.len(), 1, "{found:?}");
    assert_eq!(found[0].id, "large-leaf:jobs");
    assert_eq!(found[0].kind, DriftKind::LargeLeaf);
    let text = &found[0].text;
    assert!(text.contains("opens on 28 types"), "{text}");
    assert!(
        text.contains("`server/jobs/run` (25), `server/jobs` (3)"),
        "{text}"
    );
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
    assert_eq!(found[0].kind, DriftKind::UndeclaredDependency);
    assert_eq!(found[0].nodes, ["jobs", "api"]);
    let text = &found[0].text;
    assert!(text.contains("4 times in 1 file, first `Queue`"), "{text}");
    assert!(text.contains("Say `uses` of `api` in `jobs`"), "{text}");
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
