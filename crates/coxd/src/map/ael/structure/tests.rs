//! The drift of small systems, and the grain of their code, told as
//! `ael` would answer of them, against code laid out here as an index
//! would tell it.

use cox_map::generate::{File, Reference, Structure};
use cox_map::generated::found::{
    Counted, Crowding, Drift, DriftKind, Grain, GrainKind, Responsibility,
};
use cox_map::generated::{FreeFunction, Function, Generated, Node, NodeKind, ROUTE, Type, Use};
use serde_json::{Value, json};

use super::{declared, found};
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
/// what they name, and its types and functions.
#[derive(Default)]
struct Said {
    components: Vec<Value>,
    inserted: Value,
    files: Vec<File>,
    references: Vec<Reference>,
    code: Vec<Code>,
}

/// A type or a function of no type.
struct Code {
    id: String,
    /// The component that owns it.
    owner: &'static str,
    module: &'static str,
    what: What,
    /// The types, functions and components whose code uses it.
    users: Vec<String>,
}

#[derive(Clone, Copy, PartialEq)]
enum What {
    Type,
    /// A type with two methods, whose code uses what it uses.
    Class,
    Function,
    Route,
}

impl Code {
    /// The uses of it, `all` being the code around: that of a type by a
    /// type is in its declaration, which tells the box alone.
    fn uses(&self, all: &[Self]) -> Vec<Use> {
        let holds = |user: &&Self| user.what == What::Type && self.what == What::Type;
        let used = |node: &String| {
            let holder = all.iter().find(|code| code.id == *node).filter(holds);
            let mut by = Self::used(holder.map_or(node, |holder| holder.owner));
            if let Some(holder) = holder {
                by.declaration = true;
                by.file = format!("{}.rs", holder.module);
                by.within = format!("{}.held", holder.id.rsplit("::").next().unwrap());
            }
            by
        };
        self.users.iter().map(used).collect()
    }

    fn used(node: &str) -> Use {
        Use {
            file: String::new(),
            line: 1,
            within: String::new(),
            declaration: false,
            function: None,
            module: String::new(),
            node: Some(node.to_owned()),
            test: false,
            writes: false,
        }
    }

    /// Puts it on `map`, at `line` of its module's file.
    fn on(&self, map: &mut Generated, line: usize, all: &[Self]) {
        let (id, owner) = (self.id.clone(), self.owner.to_owned());
        let name = id.rsplit("::").next().unwrap_or_default().to_owned();
        let (module, file) = (self.module.to_owned(), format!("{}.rs", self.module));
        if matches!(self.what, What::Type | What::Class) {
            let method = |name: &str| Function {
                key: format!("{id}::{name}"),
                name: name.to_owned(),
                implements: None,
                sig: String::new(),
                file: file.clone(),
                line,
                doc: String::new(),
                code: None,
                uses: Vec::new(),
                calls: Vec::new(),
            };
            let functions = match self.what {
                What::Class => vec![method("open"), method("close")],
                _ => Vec::new(),
            };
            let ty = Type {
                id: id.clone(),
                name,
                module,
                owner,
                kind: "struct".to_owned(),
                file: file.clone(),
                line,
                doc: String::new(),
                fields: Vec::new(),
                functions,
                uses: self.uses(all),
                code: Vec::new(),
            };
            map.types.insert(id, ty);
            return;
        }
        let node = Node {
            name: name.clone(),
            icon: None,
            kind: NodeKind::Function,
            place: None,
            code: (self.what == What::Route).then(|| ROUTE.to_owned()),
            owns: Vec::new(),
        };
        map.nodes.insert(id.clone(), node);
        let function = Function {
            key: id.clone(),
            name,
            implements: None,
            sig: String::new(),
            file,
            line,
            doc: String::new(),
            code: None,
            uses: self.uses(all),
            calls: Vec::new(),
        };
        let free = FreeFunction {
            module,
            owner,
            function,
            fields: Vec::new(),
            functions: Vec::new(),
        };
        map.functions.insert(id, free);
    }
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

    /// `count` of `what` in the module `module` of `jobs`, each used by
    /// the one before it and the first by `users`: named `name` and a
    /// number.
    fn chain(
        &mut self,
        module: &'static str,
        name: &str,
        what: What,
        count: usize,
        users: &[&str],
    ) {
        for at in 0..count {
            let users = match at {
                0 => users.iter().map(|user| (*user).to_owned()).collect(),
                at => vec![format!("{module}::{name}{}", at - 1)],
            };
            self.code.push(Code {
                id: format!("{module}::{name}{at}"),
                owner: "jobs",
                module,
                what,
                users,
            });
        }
    }

    /// Has the code `from` use the code `to`.
    fn uses(&mut self, from: &str, to: &str) {
        let to = self.code.iter_mut().find(|code| code.id == to);
        to.unwrap().users.push(from.to_owned());
    }

    /// `count` components inside `desk`, a box of the app's, each a
    /// file: with `lines`, by their places, of which names which.
    fn desk(&mut self, count: usize, lines: impl IntoIterator<Item = (usize, usize)>) {
        self.say("desk", Some("app"), &[], &["desk/lib.rs"]);
        self.rust("desk/lib.rs", "desk");
        let path = |at: usize| format!("desk/pane_{at:02}.rs");
        for at in 0..count {
            let id = format!("pane_{at:02}");
            self.say(&id, Some("desk"), &[], &[&path(at)]);
            self.rust(&path(at), &format!("desk/{id}"));
        }
        for (from, to) in lines {
            self.names(&path(from), &path(to));
        }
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
        for (at, code) in self.code.iter().enumerate() {
            code.on(&mut map, at + 1, &self.code);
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

/// The ways the level of the box `desk` hangs together.
fn crowding(said: &Said) -> Vec<Crowding> {
    let found = said.grain().into_iter();
    let kinds = found.filter(|found| found.id == "crowded-level:desk");
    let ways = kinds.flat_map(|found| match found.kind {
        GrainKind::CrowdedLevel { crowding, .. } => crowding,
        kind @ GrainKind::MixedResponsibilities { .. } => panic!("{kind:?}"),
    });
    ways.collect()
}

fn panes(places: impl IntoIterator<Item = usize>) -> Vec<String> {
    let id = |at| format!("pane_{at:02}");
    places.into_iter().map(id).collect()
}

#[test]
fn a_level_of_many_peers_is_not_crowded() {
    let mut said = Said::app();
    said.desk(60, []);
    assert_eq!(crowding(&said), []);

    // Screens that each stand on the same few boxes, and a few that open
    // each of them.
    let mut said = Said::app();
    let shared = (6..60).flat_map(|at| (0..3).map(move |base| (at, base)));
    let opened = (6..60).flat_map(|at| (3..6).map(move |opens| (opens, at)));
    said.desk(60, shared.chain(opened));
    assert_eq!(crowding(&said), []);

    // Few screens, each of which uses a third of the level by that.
    let mut said = Said::app();
    said.desk(
        12,
        (4..12).flat_map(|at| (0..4).map(move |base| (at, base))),
    );
    assert_eq!(crowding(&said), []);
}

#[test]
fn a_level_most_of_which_is_in_a_ring_is_crowded() {
    let ring = |count: usize| (0..count).map(move |at| (at, (at + 1) % count));
    let mut said = Said::app();
    said.desk(12, ring(6));
    assert_eq!(crowding(&said), [], "half of it");

    let mut said = Said::app();
    said.desk(12, ring(7));
    let found = said.grain();
    assert_eq!(found.len(), 1, "{found:?}");
    assert_eq!(found[0].id, "crowded-level:desk");
    assert_eq!(found[0].nodes, ["desk"]);
    assert_eq!(
        found[0].kind,
        GrainKind::CrowdedLevel {
            parts: 12,
            crowding: vec![Crowding::Ring { parts: panes(0..7) }],
        }
    );
    assert_eq!(
        found[0].text,
        "The 12 components on the level of `desk` are no independent peers: 7 of them use one \
         another in a ring (pane_00, pane_01, pane_02, pane_03 and 3 more). `.ael/` shows the \
         code as it is. In the code, gather those that work together under a module of their \
         own, or take out what makes them use one another, then have `.ael/` follow"
    );
    // The box's root, which the modules are right under.
    let at: Vec<(&str, usize)> = (found[0].at.iter())
        .map(|at| (at.file.as_str(), at.line))
        .collect();
    assert_eq!(at, [("desk/lib.rs", 1)]);

    // The whole of a small level is seen at once.
    let mut said = Said::app();
    said.desk(6, ring(6));
    assert_eq!(crowding(&said), []);
}

#[test]
fn a_level_with_many_lines_beside_what_all_of_it_uses_is_crowded() {
    // Each uses the three after it, and all use the last.
    let lines = |ahead: usize| {
        let to = move |at: usize| (1..=ahead).map(move |step| (at, at + step));
        let after = (0..12).flat_map(to).filter(|(_, to)| *to < 12);
        after.chain((0..12).map(|at| (at, 12)))
    };
    let mut said = Said::app();
    said.desk(13, lines(3));
    let ways = crowding(&said);
    assert_eq!(
        ways.first(),
        Some(&Crowding::Lateral {
            lines: 30,
            among: 12,
            shared: panes([12]),
        }),
        "{ways:?}"
    );

    // Each uses all after it: most use much of the level, or are used by
    // much of it, and there is no ring.
    let mut said = Said::app();
    said.desk(
        12,
        (0..12).flat_map(|at| (at + 1..12).map(move |to| (at, to))),
    );
    let ways = crowding(&said);
    assert!(
        matches!(ways.as_slice(), [Crowding::Lateral { .. }]),
        "{ways:?}"
    );

    let mut said = Said::app();
    said.desk(13, lines(1));
    assert_eq!(crowding(&said), [], "a chain is read along");
}

#[test]
fn a_level_of_groups_with_little_between_them_is_crowded() {
    // Two groups of five, in each of which each uses the next two.
    let group = |from: usize| {
        let next = move |at: usize| [(from + at, from + at + 1), (from + at, from + at + 2)];
        (0..5).flat_map(next).filter(move |(_, to)| *to < from + 5)
    };
    let mut said = Said::app();
    said.desk(11, group(0).chain(group(5)));
    assert_eq!(
        crowding(&said),
        [Crowding::Groups {
            groups: vec![panes(0..5), panes(5..10)],
        }]
    );
}

#[test]
fn a_crowded_level_of_a_box_that_owns_no_code_itself_has_no_place() {
    let mut said = Said::app();
    said.desk(10, (0..10).map(|at| (at, (at + 1) % 10)));
    said.files.retain(|file| file.path != "desk/lib.rs");
    for reference in &mut said.references {
        reference.from -= 1;
        reference.to -= 1;
    }
    let found = said.grain();
    assert_eq!(found.len(), 1, "{found:?}");
    assert_eq!(found[0].id, "crowded-level:desk");
    assert_eq!(found[0].at, []);
}

#[test]
fn a_library_is_of_the_level_of_each_box_that_holds_it() {
    let ring = |with: Option<&str>| {
        let mut said = Said::app();
        said.desk(10, (0..5).map(|at| (at, at + 1)));
        said.say("kit", Some("app"), &[], &["kit/**"]);
        said.rust("kit/src/lib.rs", "kit");
        said.inserted = json!({ "c4_roles": [
            { "target": { "kind": "component", "id": "kit" }, "role": "library" },
        ] });
        said.say("user", Some("desk"), with.as_slice(), &[]);
        said.names("desk/pane_05.rs", "kit/src/lib.rs");
        said.names("kit/src/lib.rs", "desk/pane_00.rs");
        crowding(&said)
    };
    assert_eq!(ring(None), []);
    let mut parts = panes(0..6);
    parts.insert(0, "kit".to_owned());
    assert_eq!(ring(Some("kit")), [Crowding::Ring { parts }]);
}

const RUN: &str = "server/jobs/run";
const RETRY: &str = "server/jobs/retry";

fn counted(name: &str, count: usize) -> Counted {
    Counted {
        name: name.to_owned(),
        count,
    }
}

#[test]
fn a_schema_is_one_responsibility_however_many_types_it_has() {
    let mut said = Said::app();
    said.chain(RUN, "T", What::Type, 60, &["api", "site"]);
    assert_eq!(said.ids(), Vec::<String>::new());

    // Types that different boxes speak in, with a function or two to read
    // them by.
    said.chain(RUN, "U", What::Type, 60, &["shared"]);
    said.chain(RUN, "read", What::Function, 3, &["api", "site"]);
    said.chain(RUN, "write", What::Function, 3, &["shared"]);
    said.uses("server/jobs/run::read2", "server/jobs/run::T0");
    said.uses("server/jobs/run::write2", "server/jobs/run::U0");
    assert_eq!(said.ids(), Vec::<String>::new());
}

#[test]
fn functions_of_one_module_that_different_boxes_use_apart_are_grain_and_no_drift() {
    let mut said = Said::app();
    said.chain(RUN, "run", What::Function, 8, &["api", "server"]);
    said.chain(RUN, "sweep", What::Function, 5, &["site"]);
    said.chain(RUN, "Swept", What::Type, 1, &["server/jobs/run::sweep0"]);
    let (drift, found) = said.found();
    assert_eq!(drift, [], "there is nothing for `.ael/` to follow");
    assert_eq!(found.len(), 1, "{found:?}");
    assert_eq!(found[0].id, "mixed-responsibilities:jobs");
    assert_eq!(found[0].nodes, ["jobs"]);
    assert_eq!(
        found[0].kind,
        GrainKind::MixedResponsibilities {
            module: RUN.to_owned(),
            responsibilities: vec![
                Responsibility {
                    lead: "run0".to_owned(),
                    modules: vec![counted(RUN, 8)],
                    types: 0,
                    functions: 8,
                    callers: vec!["api".to_owned(), "server".to_owned()],
                    uses: Vec::new(),
                },
                Responsibility {
                    lead: "sweep0".to_owned(),
                    modules: vec![counted(RUN, 6)],
                    types: 1,
                    functions: 5,
                    callers: vec!["site".to_owned()],
                    uses: Vec::new(),
                },
            ],
        }
    );
    assert_eq!(
        found[0].text,
        "Jobs (`jobs`) is of 2 responsibilities that hardly use one another: `run0` and 7 more, \
         in `server/jobs/run` (8), used by api and server; `sweep0` and 5 more, in \
         `server/jobs/run` (6), used by site. `.ael/` shows the code as it is: `server/jobs/run` \
         mixes them. Split it along them in the code, then declare a component for each"
    );
    let at: Vec<(&str, usize)> = (found[0].at.iter())
        .map(|at| (at.file.as_str(), at.line))
        .collect();
    assert_eq!(
        at,
        [("server/jobs/run.rs", 1), ("server/jobs/run.rs", 9)],
        "where each starts"
    );
}

#[test]
fn responsibilities_the_code_has_in_modules_of_their_own_are_drift() {
    let mut said = Said::app();
    said.chain(RUN, "run", What::Function, 8, &["api"]);
    said.chain(RETRY, "retry", What::Function, 5, &["site"]);
    let (found, grain) = said.found();
    assert_eq!(grain, [], "the code is split, and `.ael/` does not follow");
    assert_eq!(found.len(), 1, "{found:?}");
    assert_eq!(found[0].id, "unsplit-submodules:jobs");
    let DriftKind::UnsplitSubmodules { responsibilities } = &found[0].kind else {
        panic!("{found:?}");
    };
    let modules: Vec<&[Counted]> = (responsibilities.iter())
        .map(|of| of.modules.as_slice())
        .collect();
    assert_eq!(modules, [[counted(RUN, 8)], [counted(RETRY, 5)]]);
    assert_eq!(
        found[0].text,
        "Jobs (`jobs`) is of 2 responsibilities that hardly use one another, and the code has \
         most of each in modules of its own: `run0` and 7 more, in `server/jobs/run` (8), used by api; \
         `retry0` and 4 more, in `server/jobs/retry` (5), used by site. Declare a component \
         inside `jobs` for each module"
    );
}

#[test]
fn a_responsibility_without_modules_of_its_own_is_grain() {
    let found = |apart: usize| {
        let mut said = Said::app();
        said.chain(RUN, "run", What::Function, 9, &["api"]);
        said.chain(RUN, "sweep", What::Function, 8 - apart, &["site"]);
        let last = format!("{RUN}::sweep{}", 7 - apart);
        said.chain(RETRY, "sweep", What::Function, apart, &[&last]);
        said.ids()
    };
    assert_eq!(found(4), ["unsplit-submodules:jobs"]);
    assert_eq!(found(3), ["mixed-responsibilities:jobs"]);
}

#[test]
fn types_with_functions_of_their_own_are_told_apart_as_functions_are() {
    let found = |what: What| {
        let mut said = Said::app();
        said.chain(RUN, "Run", what, 8, &["api"]);
        said.chain(RUN, "Swept", what, 5, &["site"]);
        said.ids()
    };
    assert_eq!(found(What::Type), Vec::<String>::new());
    assert_eq!(found(What::Class), ["mixed-responsibilities:jobs"]);
}

#[test]
fn a_responsibility_built_on_what_all_of_the_other_uses_is_no_other() {
    let found = |built: usize| {
        let mut said = Said::app();
        said.chain(RUN, "git", What::Function, 1, &["api"]);
        let git = format!("{RUN}::git0");
        said.chain(RUN, "run", What::Function, 30, &["api"]);
        said.chain(RUN, "sweep", What::Function, 9, &["site"]);
        for at in 0..30 {
            said.uses(&format!("{RUN}::run{at}"), &git);
        }
        for at in 0..built {
            said.uses(&format!("{RUN}::sweep{at}"), &git);
        }
        said.ids()
    };
    assert_eq!(found(1), ["mixed-responsibilities:jobs"]);
    assert_eq!(found(3), Vec::<String>::new());
}

#[test]
fn responsibilities_whose_types_hold_one_another_are_one() {
    let found = |held: usize| {
        let mut said = Said::app();
        for (name, holds, user) in [("run", "Run", "api"), ("sweep", "Swept", "site")] {
            said.chain(RUN, name, What::Function, 6, &[user]);
            for at in 0..4 {
                let user = format!("{RUN}::{name}{at}");
                said.code.push(Code {
                    id: format!("{RUN}::{holds}{at}"),
                    owner: "jobs",
                    module: RUN,
                    what: What::Type,
                    users: vec![user],
                });
            }
        }
        // A type of the one holds a type of the other.
        for at in 0..held {
            said.uses(&format!("{RUN}::Run{at}"), &format!("{RUN}::Swept{at}"));
        }
        said.ids()
    };
    assert_eq!(found(1), ["mixed-responsibilities:jobs"]);
    assert_eq!(found(4), Vec::<String>::new());
}

#[test]
fn what_is_for_the_same_boxes_or_helps_another_is_no_responsibility_of_its_own() {
    // For the same boxes.
    let mut said = Said::app();
    said.chain(RUN, "run", What::Function, 8, &["api", "site"]);
    said.chain(RUN, "sweep", What::Function, 6, &["api"]);
    assert_eq!(said.ids(), Vec::<String>::new());

    // Used by nothing outside the box.
    let mut said = Said::app();
    said.chain(RUN, "run", What::Function, 8, &["api"]);
    said.chain(RUN, "sweep", What::Function, 6, &["server/jobs/run::run7"]);
    assert_eq!(said.ids(), Vec::<String>::new());

    // Used by the other as much as by another box.
    let mut said = Said::app();
    said.chain(RUN, "run", What::Function, 8, &["api"]);
    let users = ["site", "server/jobs/run::run2", "server/jobs/run::run5"];
    said.chain(RUN, "sweep", What::Function, 5, &users);
    assert_eq!(said.ids(), Vec::<String>::new());

    // A helper or two beside what the box is for.
    let mut said = Said::app();
    said.chain(RUN, "run", What::Function, 40, &["api"]);
    said.chain(RUN, "sweep", What::Function, 6, &["site"]);
    assert_eq!(said.ids(), Vec::<String>::new());
}

#[test]
fn routes_are_told_apart_by_the_boxes_they_use() {
    let routes = |other: &'static str| {
        let mut said = Said::app();
        for (name, uses) in [("GET", "api"), ("PUT", other)] {
            said.chain(RUN, name, What::Route, 6, &[]);
            let last = format!("{RUN}::{name}5");
            said.code.push(Code {
                id: format!("{uses}::{name}"),
                owner: uses,
                module: uses,
                what: What::Function,
                users: vec![last],
            });
        }
        said.grain()
    };
    assert_eq!(routes("api"), []);
    let found = routes("site");
    assert_eq!(found.len(), 1, "{found:?}");
    assert!(
        found[0].text.contains(
            "`GET1` and 5 more, in `server/jobs/run` (6), reached by its routes, which use \
             api; `PUT1` and 5 more, in `server/jobs/run` (6), reached by its routes, which \
             use site"
        ),
        "{}",
        found[0].text
    );
}

#[test]
fn a_box_with_components_inside_it_is_not_held_to_one_responsibility() {
    let mut said = Said::app();
    said.chain(RUN, "run", What::Function, 8, &["api"]);
    said.chain(RUN, "sweep", What::Function, 6, &["site"]);
    said.say("runner", Some("jobs"), &[], &[]);
    assert_eq!(said.ids(), Vec::<String>::new());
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
    said.chain(RUN, "run", What::Function, 8, &["api"]);
    said.chain(RUN, "sweep", What::Function, 6, &["site"]);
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
         mixed-responsibilities: 1\n\
         \n\
         mixed-responsibilities:jobs\n  \
         Jobs (`jobs`) is of 2 responsibilities that hardly use one another: `run0` and 7 more, \
         in `server/jobs/run` (8), used by api; `sweep0` and 5 more, in \
         `server/jobs/run` (6), used by site. `.ael/` shows the code as it is: `server/jobs/run` \
         mixes them. Split it along them in the code, then declare a component for each\n  \
         server/jobs/run.rs:1\n  \
         server/jobs/run.rs:9"
    );
    assert_eq!(super::shell::told(&[], &[]), "Drift: 0\n\nCode grain: 0");
}
