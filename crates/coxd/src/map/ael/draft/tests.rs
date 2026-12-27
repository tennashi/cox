//! The draft of a map, on small repositories told as files: what the
//! rules make of each, what a meaning changes, what is wrong with one,
//! and the texts written.

mod around;
mod read;
mod safe;

use std::collections::{BTreeMap, BTreeSet};

use serde_json::{Value, json};

use super::facts::{Facts, Tree};
use super::meaning::{Meaning, Role};
use super::plan::{Plan, Refused};
use super::write;
use crate::map::ael::Workspace;
use crate::testing::{TempDir, run_git};

/// A repository, as the texts of its files.
struct Repo {
    name: &'static str,
    files: BTreeMap<String, String>,
}

impl Repo {
    fn new(name: &'static str, files: &[(&str, &str)]) -> Self {
        let files = files
            .iter()
            .map(|(path, text)| ((*path).to_owned(), (*text).to_owned()));
        Self {
            name,
            files: files.collect(),
        }
    }

    fn facts(&self) -> Facts {
        let files: Vec<String> = self.files.keys().cloned().collect();
        let read = |path: &str| self.files.get(path).cloned();
        Facts::read(self.name, &Tree::new(&files, &read))
    }

    /// The plan as `meaning` says, with defaults for the names when
    /// `defaults`.
    fn plan(&self, meaning: &Value, defaults: bool) -> Result<Plan, Vec<String>> {
        self.refused(meaning, defaults)
            .map_err(|refused| refused.told())
    }

    /// As [`Repo::plan`], with the plan as it stands where the meaning
    /// has problems.
    fn refused(&self, meaning: &Value, defaults: bool) -> Result<Plan, Refused> {
        let meaning = Meaning::parse(meaning).map_err(|problem| Refused {
            problems: vec![problem],
            plan: None,
        })?;
        let read = |path: &str| self.files.get(path).cloned();
        Plan::of(&self.facts(), &meaning, defaults, &read)
    }

    /// The repository in a folder of its own, which Git answers for.
    fn on_disk(&self) -> TempDir {
        let folder = TempDir::new();
        self.put(folder.path());
        folder
    }

    /// The repository in the folder `at`, which Git answers for.
    fn put(&self, at: &std::path::Path) {
        std::fs::create_dir_all(at).unwrap();
        run_git(at, &["init", "--quiet"]).unwrap();
        for (path, text) in &self.files {
            let file = at.join(path);
            std::fs::create_dir_all(file.parent().unwrap()).unwrap();
            std::fs::write(file, text).unwrap();
        }
    }

    /// The files written for `meaning`, with defaults for the names,
    /// once they are seen to be what `ael` reads without a finding of
    /// its own: every component with an id of its own, and every glob,
    /// of what is owned and of what is left out, one that takes a file
    /// of the repository.
    fn sound(&self, meaning: &Value) -> BTreeMap<String, String> {
        let written = self.written(meaning);
        let mut ids: BTreeSet<&str> = BTreeSet::new();
        let mut globs: Vec<&str> = Vec::new();
        for (path, text) in &written {
            if std::path::Path::new(path)
                .extension()
                .is_some_and(|ext| ext == "k")
            {
                let declared = text.lines().filter_map(|line| {
                    let id = line.strip_prefix("ael.Component(\"")?;
                    id.split('"').next()
                });
                for id in declared {
                    assert!(ids.insert(id), "two components are `{id}`:\n{text}");
                }
                let bound = text.split("impl.glob(\"").skip(1);
                globs.extend(bound.filter_map(|glob| glob.split("\")").next()));
            }
        }
        let module = &written[".ael/kcl.mod"];
        let ignored = module.split_once("ignore = [").unwrap().1;
        let ignored = ignored.lines().filter_map(|line| {
            let glob = line.trim().strip_prefix('"')?;
            glob.strip_suffix("\",")
        });
        globs.extend(ignored);
        for glob in globs {
            let mut read = globset::GlobBuilder::new(glob);
            let read = read.literal_separator(true).build().unwrap();
            let read = read.compile_matcher();
            assert!(
                self.files.keys().any(|file| read.is_match(file)),
                "the glob `{glob}` takes no file"
            );
        }
        written
    }

    /// The plan the rules alone make.
    fn ruled(&self) -> Plan {
        self.plan(&json!({}), true).unwrap()
    }

    /// The files written for `meaning`, with defaults for the names.
    fn written(&self, meaning: &Value) -> BTreeMap<String, String> {
        write::files(&self.facts(), &self.plan(meaning, true).unwrap())
    }

    /// What is wrong with `meaning`, with no defaults.
    fn problems(&self, meaning: &Value) -> Vec<String> {
        self.plan(meaning, false).unwrap_err()
    }
}

/// The role of the candidate `key` of `plan`.
fn role(plan: &Plan, key: &str) -> Role {
    let candidate = plan
        .candidates
        .iter()
        .find(|candidate| candidate.key == key);
    candidate
        .unwrap_or_else(|| panic!("no candidate {key}: {:#?}", plan.candidates))
        .role
        .clone()
}

/// The ids of the containers of `plan` that are stores, or are none.
fn ids(plan: &Plan, stores: bool) -> Vec<&str> {
    let of = plan
        .containers
        .iter()
        .filter(|one| one.store.is_some() == stores);
    of.map(|one| one.named.id.as_str()).collect()
}

/// What the container `id` of `plan` owns.
fn owns<'p>(plan: &'p Plan, id: &str) -> &'p [String] {
    &plan
        .container(id)
        .unwrap_or_else(|| panic!("no container {id}"))
        .owns
}

/// The lines of `plan`, each as `from -> to`.
fn lines(plan: &Plan) -> Vec<String> {
    let lines = plan
        .lines
        .iter()
        .map(|line| format!("{} -> {}", line.from, line.to));
    lines.collect()
}

/// A Cargo workspace: a window, the daemon it runs as a library, a
/// stand-in agent and the build's tool.
fn workspace() -> Repo {
    Repo::new(
        "shop",
        &[
            (
                "Cargo.toml",
                "[workspace]\nmembers = [\"crates/*\", \"xtask\"]\n",
            ),
            (
                "crates/shop/Cargo.toml",
                "[package]\nname = \"shop\"\n\n[dependencies]\nshopd = { path = \"../shopd\" }\n",
            ),
            (
                "crates/shop/src/main.rs",
                "fn main() {\n    shopd::run();\n}\n",
            ),
            (
                "crates/shopd/Cargo.toml",
                "[package]\nname = \"shopd\"\n\n[dependencies]\nrusqlite = \"0.31\"\n",
            ),
            (
                "crates/shopd/src/lib.rs",
                "use rusqlite::Connection;\n\npub fn run() {\n    let _ = \
                 Connection::open(\"shop.db\");\n    let _ = \
                 \"https://api.github.com/repos\";\n}\n",
            ),
            (
                "crates/shop-fake-agent/Cargo.toml",
                "[package]\nname = \"shop-fake-agent\"\n",
            ),
            ("crates/shop-fake-agent/src/main.rs", "fn main() {}\n"),
            ("xtask/Cargo.toml", "[package]\nname = \"xtask\"\n"),
            ("xtask/src/main.rs", "fn main() {}\n"),
            (
                "README.md",
                "# Shop\n\nSee https://docs.rs/rusqlite for the store.\n",
            ),
        ],
    )
}

/// A bun workspace whose one server Terraform runs as two services.
fn services() -> Repo {
    Repo::new(
        "orders",
        &[
            (
                "package.json",
                "{\"name\": \"orders\", \"private\": true, \"workspaces\": [\"apps/*\", \
                 \"packages/*\"]}",
            ),
            (
                "apps/api/package.json",
                "{\"name\": \"@orders/api\", \"scripts\": {\"start\": \"bun src/main.ts\"}, \
                 \"dependencies\": {\"@orders/model\": \"workspace:*\", \"pg\": \"^8\"}}",
            ),
            (
                "apps/api/src/main.ts",
                "import { Pool } from \"pg\";\nimport { order } from \
                 \"@orders/model\";\n\nexport const pool = new Pool();\nawait \
                 fetch(\"https://api.stripe.com/v1/charges\");\nconsole.log(order);\n",
            ),
            (
                "apps/api/Dockerfile",
                "FROM oven/bun\nWORKDIR /app\nCOPY . .\nCMD [\"bun\", \"src/main.ts\", \
                 \"serve\"]\n",
            ),
            (
                "packages/model/package.json",
                "{\"name\": \"@orders/model\"}",
            ),
            ("packages/model/src/index.ts", "export const order = 1;\n"),
            (
                "infra/main.tf",
                "resource \"google_cloud_run_v2_service\" \"public\" {\n  name = \
                 \"orders-api-public\"\n  template {\n    containers {\n      args = \
                 [\"serve-public\"]\n    }\n  }\n}\n\nresource \
                 \"google_cloud_run_v2_service\" \"admin\" {\n  name = \
                 \"orders-api-admin\"\n  template {\n    containers {\n      args = \
                 [\"serve-admin\"]\n    }\n  }\n}\n\nresource \"google_sql_database\" \
                 \"api\" {\n  name = \"api\"\n}\n",
            ),
        ],
    )
}

/// A Go module with two commands over one package of its own.
fn module() -> Repo {
    Repo::new(
        "scan",
        &[
            (
                "go.mod",
                "module example.com/scan\n\ngo 1.22\n\nrequire cloud.google.com/go/firestore \
                 v1.15.0\n",
            ),
            (
                "cmd/server/main.go",
                "package main\n\nimport \"example.com/scan/internal/store\"\n\nfunc main() {\n\t\
                 store.Open()\n}\n",
            ),
            ("cmd/migrate/main.go", "package main\n\nfunc main() {}\n"),
            (
                "internal/store/store.go",
                "package store\n\nimport \"cloud.google.com/go/firestore\"\n\nfunc Open() \
                 *firestore.Client {\n\treturn nil\n}\n",
            ),
        ],
    )
}

#[test]
fn a_workspace_is_its_program_with_the_libraries_only_it_uses() {
    let plan = workspace().ruled();
    assert_eq!(role(&plan, "crates/shop"), Role::Container);
    assert_eq!(role(&plan, "crates/shopd"), Role::Library);
    assert_eq!(role(&plan, "crates/shop-fake-agent"), Role::LeftOut);
    assert_eq!(role(&plan, "xtask"), Role::LeftOut);
    assert_eq!(role(&plan, "crates/shopd#sqlite"), Role::Container);
    assert_eq!(owns(&plan, "shop_app"), ["crates/shop", "crates/shopd"]);
    assert_eq!(plan.ignore, ["crates/shop-fake-agent", "xtask"]);
}

#[test]
fn the_program_named_as_the_system_is_its_app_and_no_id_is_asked_for() {
    let plan = workspace().ruled();
    assert_eq!(ids(&plan, false), ["shop_app"]);
    assert_eq!(plan.notes, Vec::<String>::new());
    let problems = workspace().problems(&json!({}));
    assert!(
        !problems.iter().any(|problem| problem.contains(".id`")),
        "{problems:#?}"
    );

    // A library made a container is its app too, and two of one name
    // are told apart by rule: no id is the meaning's to give.
    let repo = Repo::new(
        "scan",
        &[
            (
                "Cargo.toml",
                "[workspace]\nmembers = [\"crates/*\", \"cli/*\"]\n",
            ),
            ("crates/scan/Cargo.toml", "[package]\nname = \"scan\"\n"),
            ("crates/scan/src/lib.rs", "pub fn run() {}\n"),
            ("crates/watch/Cargo.toml", "[package]\nname = \"watch\"\n"),
            ("crates/watch/src/lib.rs", "pub fn run() {}\n"),
            ("cli/watch/Cargo.toml", "[package]\nname = \"watch\"\n"),
            ("cli/watch/src/main.rs", "fn main() {}\n"),
        ],
    );
    let meaning = json!({
        "roles": [
            { "key": "crates/scan", "role": "container", "why": "runs as a daemon" },
            { "key": "crates/watch", "role": "container", "why": "runs as a daemon" },
        ],
    });
    let plan = repo.plan(&meaning, true).unwrap();
    assert_eq!(ids(&plan, false), ["src_watch", "scan_app", "watch"]);
    assert!(
        !plan.notes.iter().any(|note| note.contains(".id`")),
        "{:#?}",
        plan.notes
    );
}

#[test]
fn no_container_is_renamed_and_one_candidate_outside_keeps_its_id() {
    let renamed = json!({
        "containers": { "shop_app": { "id": "window", "title": "Window" } },
        "outside": [{ "of": ["outside:github"], "id": "code_host", "title": "GitHub" }],
    });
    let refused = workspace().refused(&renamed, true).unwrap_err();
    assert_eq!(
        refused.told(),
        [
            "`containers.shop_app.id` is given: a container's id is made by rule, the same \
             whoever draws the map, and is not the meaning's to change. Its `title` is what a \
             reader sees, so say its name there, and take the `id` out",
            "`outside[0].id` is given for the one candidate `outside:github`, which keeps the \
             id the rules gave it, `github`: an entry of `outside` takes an `id` only with \
             two or more candidates in `of`, or with none. Its `title` is what a reader sees, \
             so say its name there, and take the `id` out",
        ]
    );
    // The boxes stand under the ids the rules gave them.
    let plan = refused.plan.unwrap();
    assert_eq!(ids(&plan, false), ["shop_app"]);
    assert_eq!(plan.around[0].named.id, "github");

    let titled = json!({
        "containers": { "shop_app": { "title": "Window" } },
        "outside": [{ "of": ["outside:github"], "title": "GitHub" }],
    });
    let plan = workspace().plan(&titled, true).unwrap();
    assert_eq!(plan.containers[0].named.title, "Window");
}

#[test]
fn a_container_has_one_more_store_of_a_kind() {
    let twice = json!({
        "more_stores": [
            { "of": "shop_app", "kind": "files", "title": "Data folder" },
            { "of": "shop_app", "kind": "files", "title": "Settings" },
        ],
    });
    let problems = workspace().plan(&twice, true).unwrap_err();
    assert_eq!(
        problems,
        [
            "`more_stores[1]` is a second store of the kind `files` of `shop_app`, after \
          `more_stores[0]`: a container has one store of a kind that no file tells of, so put \
          the two together, as its \"Data folder\" is all the files it keeps"
        ]
    );

    let each = json!({
        "more_stores": [
            { "of": "shop_app", "kind": "files" },
            { "of": "shop_app", "kind": "cache" },
        ],
    });
    let plan = workspace().plan(&each, true).unwrap();
    assert_eq!(
        ids(&plan, true),
        ["shop_app_db", "shop_app_files", "shop_app_cache"]
    );
}

#[test]
fn the_hosts_of_one_thing_served_from_several_domains_are_one_system_outside() {
    let hosts = [
        "https://fcm.googleapis.com/fcm/send",
        "https://updates.push.services.mozilla.com/wpush",
        "https://web.push.apple.com/x",
        "https://db5.notify.windows.com/w",
        "https://api.push.apple.com/3/device",
        "https://accounts.google.com/o/oauth2",
        "https://www.googleapis.com/oauth2/v3/certs",
        "https://www.gstatic.com/iap/verify/public_key",
        "https://lh3.googleusercontent.com/a",
        "https://www.google.com/search",
        "https://api.apple.com/v1",
        "https://notgoogle.com/v1",
    ];
    let quoted: Vec<String> = hosts.iter().map(|host| format!("\"{host}\"")).collect();
    let main = format!("fn main() {{\n    let _ = [{}];\n}}\n", quoted.join(", "));
    let repo = Repo::new(
        "notify",
        &[
            ("Cargo.toml", "[package]\nname = \"notify\"\n"),
            ("src/main.rs", &main),
        ],
    );
    let facts = repo.facts();
    let keys: Vec<&str> = facts.outsiders.iter().map(|one| one.key.as_str()).collect();
    assert_eq!(
        keys,
        [
            "outside:apple",
            "outside:google",
            "outside:notgoogle",
            "outside:web_push"
        ]
    );
    let of = |id: &str| -> Vec<&str> {
        let traces = facts.outside.iter().filter(|trace| trace.of == id);
        traces.map(|trace| trace.value.as_str()).collect()
    };
    assert_eq!(
        of("web_push"),
        [
            "api.push.apple.com",
            "db5.notify.windows.com",
            "fcm.googleapis.com",
            "updates.push.services.mozilla.com",
            "web.push.apple.com"
        ]
    );
    assert_eq!(
        of("google"),
        [
            "accounts.google.com",
            "lh3.googleusercontent.com",
            "www.google.com",
            "www.googleapis.com",
            "www.gstatic.com"
        ]
    );
}

#[test]
fn the_meaning_makes_a_library_the_container_it_runs_as() {
    let meaning = json!({
        "roles": [{ "key": "crates/shopd", "role": "container", "why": "runs as `shop --daemon`" }],
        "lines": [{ "from": "shop_app", "to": "shopd", "evidence": "crates/shop/src/main.rs:2" }],
    });
    let plan = workspace().plan(&meaning, true).unwrap();
    assert_eq!(ids(&plan, false), ["shop_app", "shopd"]);
    assert_eq!(owns(&plan, "shop_app"), ["crates/shop"]);
    assert_eq!(owns(&plan, "shopd"), ["crates/shopd"]);
    // The store is its one user's, and the host is called from the
    // code it is in.
    assert_eq!(ids(&plan, true), ["shopd_db"]);
    assert_eq!(
        lines(&plan),
        ["shop_app -> shopd", "shopd -> github", "shopd -> shopd_db"]
    );
    assert_eq!(
        plan.interfaces
            .iter()
            .map(|one| one.named.id.as_str())
            .collect::<Vec<_>>(),
        ["github_api", "shopd_api"]
    );
}

#[test]
fn a_program_run_as_two_services_is_two_containers_over_the_systems_code() {
    let plan = services().ruled();
    assert_eq!(role(&plan, "apps/api"), Role::Library);
    assert_eq!(role(&plan, "packages/model"), Role::Library);
    assert_eq!(
        role(&plan, "apps/api/Dockerfile"),
        Role::PartOf("apps/api".to_owned())
    );
    assert_eq!(ids(&plan, false), ["admin", "public"]);
    assert!(owns(&plan, "admin").is_empty() && owns(&plan, "public").is_empty());
    assert_eq!(plan.system_owns, ["apps/api", "packages/model"]);
    // The driver in the code and the database of the infrastructure are
    // one store, which both services reach.
    assert_eq!(
        role(&plan, "apps/api#postgresql"),
        Role::PartOf("infra/main.tf#google_sql_database.api".to_owned())
    );
    assert_eq!(ids(&plan, true), ["api_db"]);
    assert_eq!(
        lines(&plan),
        [
            "admin -> api_db",
            "admin -> stripe",
            "public -> api_db",
            "public -> stripe"
        ]
    );
}

#[test]
fn two_commands_of_a_module_own_their_entries_and_the_system_the_rest() {
    let plan = module().ruled();
    assert_eq!(ids(&plan, false), ["migrate", "server"]);
    assert_eq!(owns(&plan, "migrate"), ["cmd/migrate"]);
    assert_eq!(owns(&plan, "server"), ["cmd/server"]);
    assert_eq!(plan.system_owns, ["."]);
    assert_eq!(ids(&plan, true), ["firestore_db"]);

    let meaning = json!({
        "roles": [{
            "key": "cmd/migrate",
            "role": { "part_of": "cmd/server" },
            "why": "run once at each deployment",
        }],
    });
    let plan = module().plan(&meaning, true).unwrap();
    assert_eq!(ids(&plan, false), ["server"]);
    assert_eq!(owns(&plan, "server"), ["."]);
    assert_eq!(ids(&plan, true), ["server_db"]);
}

#[test]
fn a_system_outside_is_a_candidate_with_an_id_made_by_rule() {
    let facts = workspace().facts();
    let keys: Vec<&str> = facts.outsiders.iter().map(|one| one.key.as_str()).collect();
    assert_eq!(keys, ["outside:github"]);
    let plan = workspace().ruled();
    assert_eq!(role(&plan, "outside:github"), Role::Outside);
    assert_eq!(
        plan.around
            .iter()
            .map(|one| one.named.id.as_str())
            .collect::<Vec<_>>(),
        ["github"]
    );

    // Left out by the meaning, it is no box.
    let left = json!({
        "roles": [{ "key": "outside:github", "role": "left_out", "why": "only an example" }],
    });
    assert_eq!(workspace().plan(&left, true).unwrap().around.len(), 0);

    // Named by its key, it keeps its id and takes what the meaning says.
    let said = json!({ "outside": [{ "of": ["outside:github"], "title": "GitHub" }] });
    let plan = workspace().plan(&said, true).unwrap();
    assert_eq!(plan.around[0].named.id, "github");
    assert_eq!(plan.around[0].named.title, "GitHub");

    // A host only a comment or a test names is left out by rule.
    let repo = Repo::new(
        "notes",
        &[
            ("Cargo.toml", "[package]\nname = \"notes\"\n"),
            (
                "src/main.rs",
                "// See https://docs.widgets.io/urls.\nfn main() {}\n\n#[cfg(test)]\nmod \
                 tests {\n    const AT: &str = \"https://api.acme.com/v1\";\n}\n",
            ),
        ],
    );
    let plan = repo.ruled();
    assert_eq!(role(&plan, "outside:widgets"), Role::LeftOut);
    assert_eq!(role(&plan, "outside:acme"), Role::LeftOut);
    assert_eq!(plan.around.len(), 0);
}

#[test]
fn several_candidates_are_one_system_outside_under_an_id_the_meaning_gives() {
    let repo = Repo::new(
        "deps",
        &[
            ("Cargo.toml", "[package]\nname = \"deps\"\n"),
            (
                "src/main.rs",
                "fn main() {\n    let _ = [\"https://registry.npmjs.org/a\", \
                 \"https://index.crates.io/b\"];\n}\n",
            ),
        ],
    );
    let plan = repo.ruled();
    let outside = |plan: &Plan| -> Vec<String> {
        plan.around.iter().map(|one| one.named.id.clone()).collect()
    };
    assert_eq!(outside(&plan), ["crates", "npmjs"]);

    let merged = json!({
        "outside": [{ "id": "package_registries", "of": ["outside:npmjs", "outside:crates"] }],
    });
    let plan = repo.plan(&merged, true).unwrap();
    assert_eq!(outside(&plan), ["package_registries"]);
    assert_eq!(lines(&plan), ["deps_app -> package_registries"]);

    let unnamed = json!({ "outside": [{ "of": ["outside:npmjs", "outside:crates"] }] });
    let problems = repo.plan(&unnamed, true).unwrap_err();
    assert!(
        problems[0].starts_with("`outside[0].id` is missing"),
        "{problems:#?}"
    );

    let unknown = json!({ "outside": [{ "of": ["outside:npm"] }] });
    let problems = repo.plan(&unknown, true).unwrap_err();
    assert!(
        problems[0].starts_with("`outside[0].of[0]` names \"outside:npm\"")
            && problems[0].contains("outside:npmjs"),
        "{problems:#?}"
    );
}

#[test]
fn what_is_wrong_with_a_meaning_names_where_and_what_is_accepted() {
    let meaning = json!({
        "roles": [
            { "key": "crates/shopd", "role": "container" },
            { "key": "crates/shop-fake", "role": "left_out", "why": "a stand-in" },
            { "key": "crates/shopd#sqlite", "role": "library", "why": "no store" },
        ],
        "containers": { "window": { "title": "Window" }, "shop_app": { "icon": "windw" } },
        "people": [{ "id": "Staff", "uses": [{ "to": "windows" }] }],
        "lines": [{ "from": "shop_app", "to": "shopd", "evidence": "crates/shop/src/nope.rs:3" }],
        "parts": { "shop_app": [{ "folders": ["crates/shop/src"] }] },
    });
    let problems = workspace().problems(&meaning);
    let has = |start: &str| problems.iter().any(|problem| problem.starts_with(start));
    assert!(has("`roles[0].why` is missing"), "{problems:#?}");
    assert!(has(
        "`roles[1].key` names \"crates/shop-fake\", which is no candidate's key"
    ));
    assert!(has(
        "`roles[2].role` is \"library\" for `crates/shopd#sqlite`"
    ));
    assert!(has(
        "`containers.window` names \"window\", which is no container's id"
    ));
    assert!(has("`containers.shop_app.icon` is \"windw\""));
    assert!(has("`people[0].id` is \"Staff\": an id is snake_case"));
    assert!(has("`people[0].uses[0].to` names \"windows\""));
    assert!(has(
        "`lines[0].evidence` names \"crates/shop/src/nope.rs\", which is no file"
    ));
    assert!(has(
        "`parts.shop_app` splits a container that owns 1 source files"
    ));
    assert!(has("`system.title` is missing"));

    let unread = workspace().problems(&json!({ "bogus": 1 }));
    assert!(unread[0].contains("unknown field `bogus`"), "{unread:#?}");
}

#[test]
fn the_same_facts_and_meaning_write_the_same_files() {
    let meaning = json!({
        "system": { "id": "orders", "title": "Orders", "statement": "Orders takes the orders of a shop and charges for them." },
        "people": [{ "id": "staff", "title": "Staff", "uses": [{ "to": "admin" }] }],
    });
    let written = services().written(&meaning);
    assert_eq!(written, services().written(&meaning));
    let paths: Vec<&str> = written.keys().map(String::as_str).collect();
    assert_eq!(
        paths,
        [
            ".ael/.gitignore",
            ".ael/containers.k",
            ".ael/kcl.mod",
            ".ael/system.k",
            ".cox/c4.k",
            ".cox/kcl.mod",
            ".cox/kcl.mod.lock",
        ]
    );
    let containers = &written[".ael/containers.k"];
    assert!(containers.contains(
        "impl.Bind(ref.component(\"orders\")) { owns = [impl.glob(\"apps/api/**\"), \
         impl.glob(\"packages/model/**\")] }"
    ));
    assert!(containers.contains(
        "ael.Use(ref.component(\"stripe\")) { purpose = \"Admin calls Stripe.\", via = \
         [ref.interface(\"stripe_api\")] }"
    ));
    let system = &written[".ael/system.k"];
    assert!(
        system.contains("statement = \"Orders takes the orders of a shop and charges for them.\"")
    );
    assert!(system.contains("ael.Component(\"stripe\") {\n    external = True"));
    assert!(
        system.contains("ael.Use(ref.component(\"admin\"))"),
        "{system}"
    );
    let c4 = &written[".cox/c4.k"];
    assert!(c4.contains("cox.C4Role(cox.component(\"staff\")) { role = \"person\" }"));
    assert!(c4.contains(
        "cox.BoundaryProfile(cox.interface(\"stripe_api\")) {\n    from_comp = \
         cox.component(\"admin\")\n    to_comp = cox.component(\"stripe\")"
    ));
}

#[test]
fn a_large_container_has_its_largest_folders_as_parts() {
    let mut files: Vec<(String, String)> = vec![
        (
            "Cargo.toml".to_owned(),
            "[package]\nname = \"big\"\n".to_owned(),
        ),
        ("src/main.rs".to_owned(), "fn main() {}\n".to_owned()),
    ];
    for nth in 0..25 {
        files.push((
            format!("src/orders/o{nth}.rs"),
            "pub struct Order;\n".to_owned(),
        ));
        let uses = "use crate::orders::Order;\npub struct Menu(Order);\n".to_owned();
        files.push((format!("src/menu/m{nth}.rs"), uses));
    }
    let files: Vec<(&str, &str)> = files
        .iter()
        .map(|(path, text)| (&**path, &**text))
        .collect();
    let repo = Repo::new("big_shop", &files);
    let plan = repo.ruled();
    let parts = &plan.parts["big"];
    let ids: Vec<&str> = parts.iter().map(|part| part.named.id.as_str()).collect();
    assert_eq!(ids, ["big_menu", "big_orders"]);
    assert!(
        lines(&plan).contains(&"big_menu -> big_orders".to_owned()),
        "{:?}",
        lines(&plan)
    );
    let written = repo.written(&json!({}));
    assert!(written[".ael/parts/big.k"].contains(
        "impl.Bind(ref.component(\"big_menu\")) { owns = [impl.glob(\"src/menu/**\")] }"
    ));

    let grouped = json!({
        "parts": { "big": [{ "folders": ["src/menu"] }, { "folders": ["src/menus"] }] },
    });
    let problems = repo.plan(&grouped, true).unwrap_err();
    assert!(
        problems[0].starts_with("`parts.big[1].folders[0]` names \"src/menus\""),
        "{problems:#?}"
    );
}

#[test]
fn a_draft_is_drafted_again_until_git_tracks_the_specification() {
    let folder = module().on_disk();
    assert_eq!(super::refused(&Workspace::beside(folder.path())), None);
    let told = super::asked(&Workspace::beside(folder.path()));
    assert!(
        told.contains("- `cmd/server`: a program `server`"),
        "{told}"
    );
    assert!(
        told.contains("Answer with `draft_map {\"meaning\": {...}}`"),
        "{told}"
    );

    let problems =
        super::drafted(&Workspace::beside(folder.path()), &json!({}), false).unwrap_err();
    assert!(problems.contains("`system.title` is missing"), "{problems}");
    assert!(
        !folder.path().join(".ael").exists(),
        "nothing is written with a problem"
    );

    let drafted = super::drafted(&Workspace::beside(folder.path()), &json!({}), true).unwrap();
    assert!(drafted.files.contains(&".ael/containers.k".to_owned()));
    assert!(folder.path().join(".cox/c4.k").is_file());
    let told = super::told::written(&drafted);
    assert!(told.contains("Containers: `migrate`, `server`."), "{told}");
    let first = std::fs::read_to_string(folder.path().join(".ael/containers.k")).unwrap();

    // The same meaning again writes the same, and another writes over
    // it: the files of the map are no facts of the repository.
    assert_eq!(super::refused(&Workspace::beside(folder.path())), None);
    super::drafted(&Workspace::beside(folder.path()), &json!({}), true).unwrap();
    let again = std::fs::read_to_string(folder.path().join(".ael/containers.k")).unwrap();
    assert_eq!(again, first);
    let meaning = json!({
        "roles": [{
            "key": "cmd/migrate",
            "role": { "part_of": "cmd/server" },
            "why": "run once at each deployment",
        }],
    });
    let drafted = super::drafted(&Workspace::beside(folder.path()), &meaning, true).unwrap();
    assert_eq!(ids(&drafted.plan, false), ["server"]);
    let over = std::fs::read_to_string(folder.path().join(".ael/containers.k")).unwrap();
    assert!(!over.contains("ael.Component(\"migrate\")"), "{over}");

    // Once somebody stages it, it is theirs.
    run_git(folder.path(), &["add", ".ael/system.k"]).unwrap();
    let refused = super::drafted(&Workspace::beside(folder.path()), &json!({}), true).unwrap_err();
    assert!(
        refused.starts_with("Git tracks files of `.ael/`") && refused.contains("`make_map`"),
        "{refused}"
    );
    assert_eq!(
        std::fs::read_to_string(folder.path().join(".ael/containers.k")).unwrap(),
        over
    );
}

#[test]
fn a_draft_removes_the_parts_an_earlier_one_wrote_and_it_writes_no_more() {
    let folder = module().on_disk();
    let parts = folder.path().join(".ael/parts");
    super::drafted(&Workspace::beside(folder.path()), &json!({}), true).unwrap();
    let earlier = format!("{}\nimport ael\n", write::MARK);
    std::fs::create_dir_all(&parts).unwrap();
    std::fs::write(parts.join("server.k"), earlier).unwrap();
    std::fs::write(parts.join("notes.md"), "kept\n").unwrap();
    super::drafted(&Workspace::beside(folder.path()), &json!({}), true).unwrap();
    assert!(!parts.join("server.k").exists(), "the earlier parts");
    assert!(parts.join("notes.md").is_file(), "no file of the draft's");
}

/// A workspace of two servers and a tool over one library, which alone
/// holds the driver of the database and the client of a system outside.
fn shared() -> Repo {
    let app = |name: &str| {
        format!(
            "{{\"name\": \"@shop/{name}\", \"scripts\": {{\"start\": \"bun src/main.ts\"}}, \
             \"dependencies\": {{\"@shop/core\": \"workspace:*\"}}}}"
        )
    };
    let main = "import { open } from \"@shop/core\";\n\nopen();\n";
    Repo::new(
        "shop",
        &[
            (
                "package.json",
                "{\"name\": \"shop\", \"private\": true, \"workspaces\": [\"apps/*\", \
                 \"packages/*\"]}",
            ),
            ("apps/api/package.json", &app("api")),
            ("apps/api/src/main.ts", main),
            ("apps/helper/package.json", &app("helper")),
            ("apps/helper/src/main.ts", main),
            (
                "apps/mail/package.json",
                "{\"name\": \"@shop/mail\", \"scripts\": {\"start\": \"bun src/main.ts\"}}",
            ),
            ("apps/mail/src/main.ts", "console.log(1);\n"),
            (
                "packages/core/package.json",
                "{\"name\": \"@shop/core\", \"dependencies\": {\"pg\": \"^8\", \"stripe\": \
                 \"^14\"}}",
            ),
            (
                "packages/core/src/index.ts",
                "import { Pool } from \"pg\";\nimport Stripe from \"stripe\";\n\nexport const \
                 open = () => [new Pool(), new Stripe(\"key\")];\n",
            ),
        ],
    )
}

#[test]
fn who_uses_a_store_seen_only_in_shared_code_is_asked_for_as_who_calls_outside_is() {
    let named = json!({ "system": { "title": "Shop", "statement": "Shop sells." } });
    let problems = shared().problems(&named);
    let has = |told: &str| problems.iter().any(|problem| problem == told);
    assert!(
        has(
            "`stores.core_db.used_by` is missing, and `core_db` is seen in `packages/core`, \
             code that api, helper share: say which of them use it"
        ),
        "{problems:#?}"
    );
    assert!(
        has(
            "`outside[of outside:stripe].from` is missing, and `stripe` is seen in \
             `packages/core`, code that api, helper share: say which of them call it"
        ),
        "{problems:#?}"
    );

    // Said, it is the line; left to the rules alone, each is drawn and
    // the plan says so.
    let said = json!({
        "stores": { "core_db": { "used_by": ["api"] } },
        "outside": [{ "of": ["outside:stripe"], "from": ["api"] }],
    });
    let plan = shared().plan(&said, true).unwrap();
    assert_eq!(lines(&plan), ["api -> core_db", "api -> stripe"]);
    let plan = shared().ruled();
    assert_eq!(
        lines(&plan),
        [
            "api -> core_db",
            "api -> stripe",
            "helper -> core_db",
            "helper -> stripe"
        ]
    );
    assert!(
        (plan.notes.iter())
            .any(|note| note.ends_with("say which of them use it, in `stores.core_db.used_by`")),
        "{:#?}",
        plan.notes
    );

    // Each one named reaches the trace.
    let unreached = json!({
        "stores": { "core_db": { "used_by": ["mail"] } },
        "outside": [{ "of": ["outside:stripe"], "from": ["mail"] }],
    });
    let problems = shared().plan(&unreached, true).unwrap_err();
    assert_eq!(
        problems,
        [
            "`stores.core_db.used_by[0]` is \"mail\", whose code holds no trace of `core_db`: \
             a user is a container the trace's file is in, or that depends on the package it \
             is in, which are: api, helper",
            "`outside[0].from[0]` is \"mail\", whose code holds no trace of `stripe`: a caller \
             is a container the trace's file is in, or that depends on the package it is in, \
             which are: api, helper",
        ]
    );

    // A store in one container's own code is that container's, unasked.
    assert_eq!(
        lines(&workspace().ruled()),
        ["shop_app -> github", "shop_app -> shop_app_db"]
    );
}

#[test]
fn a_system_outside_that_leaves_no_trace_calls_in_or_is_called_by_a_line_with_evidence() {
    let called = json!({
        "outside": [{ "id": "agent", "title": "Agent" }],
        "lines": [{ "from": "shop_app", "to": "agent", "evidence": "crates/shopd/src/lib.rs:3" }],
    });
    let plan = workspace().plan(&called, true).unwrap();
    assert!(lines(&plan).contains(&"shop_app -> agent".to_owned()));
    assert!(
        (plan.notes.iter()).any(|note| note.starts_with("`agent` leaves no trace in the files")),
        "{:#?}",
        plan.notes
    );

    let calls_in = json!({ "outside": [{ "id": "phone", "to": ["shop_app"] }] });
    let plan = workspace().plan(&calls_in, true).unwrap();
    assert!(lines(&plan).contains(&"phone -> shop_app".to_owned()));

    // The line to it has its evidence, as any line.
    let unfounded = json!({
        "outside": [{ "id": "agent" }],
        "lines": [{ "from": "shop_app", "to": "agent" }],
    });
    let problems = workspace().plan(&unfounded, true).unwrap_err();
    assert_eq!(problems.len(), 1, "{problems:#?}");
    assert!(
        problems[0].starts_with("`lines[0].evidence` is missing"),
        "{problems:#?}"
    );

    let alone = json!({ "outside": [{ "id": "agent" }] });
    let problems = workspace().plan(&alone, true).unwrap_err();
    assert_eq!(problems.len(), 1, "{problems:#?}");
    assert!(
        problems[0]
            .starts_with("`outside[0]` has no `of`, no `to` and no line of `lines` at `agent`"),
        "{problems:#?}"
    );
}

#[test]
fn what_is_wrong_is_told_under_the_boxes_as_they_stand() {
    let roles = json!({
        "roles": [{ "key": "crates/shopd", "role": "container", "why": "runs as `shop --daemon`" }],
    });
    let refused = workspace().refused(&roles, false).unwrap_err();
    let told = super::told::problems(&refused);
    let expected = "Nothing was written: the meaning has 11 problems to fix. Fix each, and call \
                    draft_map with the whole meaning again.\n\
                    The boxes of `shop` as they stand, by their ids:\n\
                    Containers: `shop_app`, `shopd`.\n\
                    Stores: `shopd_db`.\n\
                    Outside: `github`.\n\
                    - `system.title` is missing: say the title of the system `shop`\n\
                    - `system.statement` is missing: say the statement of the system `shop`\n\
                    `shop_app`:\n\
                    - `containers.shop_app.title` is missing: say the title of the container \
                    `shop_app`\n\
                    - `containers.shop_app.statement` is missing: say the statement of the \
                    container `shop_app`\n\
                    - the container `shop_app` has no line: ";
    assert!(told.starts_with(expected), "{told}");
    let under = |id: &str| told.find(&format!("\n`{id}`:\n")).unwrap();
    assert!(
        under("shop_app") < under("shopd")
            && under("shopd") < under("shopd_db")
            && under("shopd_db") < under("github"),
        "{told}"
    );

    // A meaning that does not read has no boxes to tell.
    let unread = workspace()
        .refused(&json!({ "bogus": 1 }), false)
        .unwrap_err();
    let told = super::told::problems(&unread);
    assert!(!told.contains("as they stand"), "{told}");
    assert!(told.contains("unknown field `bogus`"), "{told}");
}

#[test]
fn a_trace_in_a_package_one_container_owns_is_that_containers_whoever_else_starts_there() {
    let mut repo = workspace();
    let check = "crates/shopd/src/bin/shop-check.rs".to_owned();
    repo.files.insert(check, "fn main() {}\n".to_owned());
    let meaning = json!({
        "system": { "title": "Shop", "statement": "Shop sells." },
        "roles": [{ "key": "crates/shopd", "role": "container", "why": "runs as `shop --daemon`" }],
    });
    let refused = repo.refused(&meaning, false).unwrap_err();
    let asked = refused
        .told()
        .into_iter()
        .filter(|told| told.contains("say which of them"));
    assert_eq!(asked.collect::<Vec<_>>(), Vec::<String>::new());
    let plan = refused.plan.unwrap();
    assert_eq!(ids(&plan, false), ["shop_app", "shopd", "check"]);
    assert_eq!(lines(&plan), ["shopd -> github", "shopd -> shopd_db"]);
}

#[test]
fn the_icon_of_a_store_is_no_programs() {
    let meaning = json!({ "containers": { "shop_app": { "icon": "store" } } });
    let problems = workspace().plan(&meaning, true).unwrap_err();
    assert_eq!(
        problems,
        [
            "`containers.shop_app.icon` is \"store\": that icon is a store's alone, a database, a \
          bucket, a queue, a cache or a data folder. A program takes one that says how it \
          runs, as server, window, terminal, phone, gear or clock"
        ]
    );
    let plan = workspace().ruled();
    assert_eq!(plan.container("shop_app_db").unwrap().icon, "store");
}

/// A daemon that serves a page to a phone from a folder of its source,
/// beside the code that serves it, with a page of its tests and one of
/// its documents.
fn serving() -> Repo {
    let page = "<!doctype html>\n<script src=\"app.js\"></script>\n";
    Repo::new(
        "relay",
        &[
            ("Cargo.toml", "[package]\nname = \"relayd\"\n"),
            ("src/main.rs", "mod phone;\n\nfn main() {}\n"),
            ("src/phone/index.html", page),
            ("src/phone/app.js", "fetch(\"/state\");\n"),
            ("src/phone/lib/queue.js", "export const queue = [];\n"),
            ("src/phone/serve.rs", "pub fn serve() {}\n"),
            ("src/phone/manifest.webmanifest", "{\"name\": \"Relay\"}\n"),
            ("src/panel/index.html", page),
            ("src/panel/app.js", "console.log(2);\n"),
            ("src/panel/draw.rs", "pub fn draw() {}\n"),
            ("src/fixtures/page/index.html", page),
            ("src/fixtures/page/app.js", "console.log(1);\n"),
            ("docs/index.html", "<!doctype html>\n<p>How it works.</p>\n"),
        ],
    )
}

#[test]
fn a_page_a_package_serves_is_a_container_of_its_scripts_by_rule() {
    let facts = serving().facts();
    let pages = facts.programs.iter().filter(|program| program.served);
    let pages: Vec<&str> = pages.map(|program| program.key.as_str()).collect();
    assert_eq!(pages, ["src/panel", "src/phone"]);

    let plan = serving().ruled();
    assert_eq!(role(&plan, "src/phone"), Role::Container);
    let candidate = plan.candidates.iter().find(|one| one.key == "src/phone");
    let candidate = candidate.unwrap();
    assert_eq!(
        candidate.what,
        "a browser app `phone`, starting at src/phone/index.html"
    );
    assert_eq!(
        candidate.why,
        "a page with its scripts that `.` serves, and its web app manifest says it is \
         installed and loaded as an app of its own"
    );
    // A page with no manifest is the package's until the meaning says
    // a browser of its own loads it, and then owns as the rule gives.
    assert_eq!(role(&plan, "src/panel"), Role::PartOf(".".to_owned()));
    let panel = plan.candidates.iter().find(|one| one.key == "src/panel");
    assert_eq!(
        panel.unwrap().why,
        "a page with its scripts that `.` serves, and nothing shows that a browser outside \
         the program loads it: it is a `container` when one does"
    );
    let loaded = json!({
        "roles": [{ "key": "src/panel", "role": "container", "why": "the staff open it" }],
    });
    let made = serving().plan(&loaded, true).unwrap();
    assert_eq!(ids(&made, false), ["relayd", "panel", "phone"]);
    assert_eq!(owns(&made, "panel"), ["src/panel"]);
    assert_eq!(
        owns(&made, "relayd"),
        [".", "src/panel/draw.rs", "src/phone/serve.rs"]
    );
    assert_eq!(ids(&plan, false), ["relayd", "phone"]);
    // The code that serves the page stays the daemon's.
    assert_eq!(owns(&plan, "phone"), ["src/phone"]);
    assert_eq!(owns(&plan, "relayd"), [".", "src/phone/serve.rs"]);
    assert_eq!(plan.container("phone").unwrap().files, 2);
    let written = serving().written(&json!({}));
    assert!(
        written[".ael/containers.k"].contains(
            "impl.Bind(ref.component(\"relayd\")) { owns = [impl.glob(\"**\"), \
             impl.glob(\"src/phone/serve.rs\")] }"
        ),
        "{}",
        written[".ael/containers.k"]
    );

    // A browser app's own folders are no pages it serves.
    let facts = services().facts();
    assert!(!facts.programs.iter().any(|program| program.served));
}

#[test]
fn a_container_the_meaning_makes_is_a_folder_and_no_file() {
    let file = json!({
        "roles": [{ "key": "src/phone/app.js", "role": "container", "why": "the phone's page" }],
    });
    let problems = serving().plan(&file, true).unwrap_err();
    assert_eq!(
        problems,
        [
            "`roles[0].key` is the file `src/phone/app.js`, and a container is a candidate or a \
          folder: name the folder that holds what runs, as `src/phone`"
        ]
    );
    let left = json!({
        "roles": [{ "key": "src/phone/app.js", "role": "left_out", "why": "generated" }],
    });
    let plan = serving().plan(&left, true).unwrap();
    assert!(plan.ignore.contains(&"src/phone/app.js".to_owned()));
}

/// A Cargo workspace of two large programs over one crate of their own,
/// `kit`, with `second`, a small program that links it too when
/// `small`.
fn kitted(small: bool) -> Repo {
    let mut files: Vec<(String, String)> = vec![(
        "Cargo.toml".to_owned(),
        "[workspace]\nmembers = [\"crates/*\"]\n".to_owned(),
    )];
    let manifest = |name: &str| {
        format!("[package]\nname = \"{name}\"\n\n[dependencies]\nkit = {{ path = \"../kit\" }}\n")
    };
    for program in ["shopd", "till"] {
        files.push((format!("crates/{program}/Cargo.toml"), manifest(program)));
        let main = "fn main() {}\n".to_owned();
        files.push((format!("crates/{program}/src/main.rs"), main));
        for nth in 0..25 {
            let uses = "use kit::paper::Paper;\npub struct Order(Paper);\n".to_owned();
            files.push((format!("crates/{program}/src/orders/o{nth}.rs"), uses));
            let menu = "pub struct Menu;\n".to_owned();
            files.push((format!("crates/{program}/src/menu/m{nth}.rs"), menu));
        }
    }
    if small {
        files.push(("crates/second/Cargo.toml".to_owned(), manifest("second")));
        let main = "use kit::paper::Paper;\nfn main() {}\n".to_owned();
        files.push(("crates/second/src/main.rs".to_owned(), main));
    }
    let kit = "[package]\nname = \"kit\"\n".to_owned();
    files.push(("crates/kit/Cargo.toml".to_owned(), kit));
    let root = "pub mod paper;\n".to_owned();
    files.push(("crates/kit/src/lib.rs".to_owned(), root));
    let paper = "pub struct Paper;\n".to_owned();
    files.push(("crates/kit/src/paper.rs".to_owned(), paper));
    let files: Vec<(&str, &str)> = files
        .iter()
        .map(|(path, text)| (&**path, &**text))
        .collect();
    Repo::new("shop", &files)
}

/// The meaning that says `crates/kit` a library that is a box.
fn kit_is_a_box() -> Value {
    json!({
        "roles": [{ "key": "crates/kit", "role": "shared_library", "why": "it has a structure of its own" }],
    })
}

#[test]
fn a_library_stays_the_systems_code_until_the_meaning_says_it_a_box() {
    let repo = kitted(false);
    let plan = repo.ruled();
    assert_eq!(role(&plan, "crates/kit"), Role::Library);
    assert_eq!(plan.libraries, []);
    assert_eq!(plan.system_owns, ["crates/kit"]);
    let written = repo.sound(&json!({}));
    assert!(!written.contains_key(".ael/libraries.k"));
    assert!(written[".cox/kcl.mod"].contains("tag = \"kcl-cox-v0.2.0\""));
    assert!(!written[".cox/c4.k"].contains("library"));
}

#[test]
fn a_library_the_meaning_says_a_box_is_a_component_of_the_system_its_users_parts_use() {
    let repo = kitted(true);
    let plan = repo.plan(&kit_is_a_box(), true).unwrap();
    let libraries: Vec<(&str, &[String])> = (plan.libraries.iter())
        .map(|library| (library.named.id.as_str(), library.owns.as_slice()))
        .collect();
    assert_eq!(libraries, [("kit", &["crates/kit".to_owned()][..])]);
    assert!(plan.system_owns.is_empty(), "{:?}", plan.system_owns);
    let to_kit: Vec<String> = lines(&plan)
        .into_iter()
        .filter(|line| line.ends_with("-> kit"))
        .collect();
    // `second` has no parts, so it draws no line: the library is inside
    // the two that have.
    assert_eq!(to_kit, ["shopd_orders -> kit", "till_orders -> kit"]);

    let written = repo.sound(&kit_is_a_box());
    assert_eq!(written, repo.sound(&kit_is_a_box()));
    assert_eq!(
        written[".ael/libraries.k"],
        format!(
            "{}\nimport ael\nimport ael.impl\nimport ael.ref\n\nael.Component(\"kit\") {{\n    \
             parent = ref.component(\"shop\")\n    title = \"Kit\"\n    statement = \"Kit is a \
             library of Shop that Cox drafted from the files of the repository and nobody has \
             described yet.\"\n}}\n\nimpl.Bind(ref.component(\"kit\")) {{ owns = \
             [impl.glob(\"crates/kit/**\")] }}\n",
            write::MARK
        )
    );
    assert!(
        written[".ael/parts/shopd.k"].contains(
            "uses = [ael.Use(ref.component(\"kit\")) { purpose = \"Orders uses Kit.\" }]"
        )
    );
    assert!(
        written[".cox/c4.k"].contains("cox.C4Role(cox.component(\"kit\")) { role = \"library\" }")
    );
    assert!(written[".cox/kcl.mod"].contains("tag = \"kcl-cox-v0.3.0\", version = \"0.3.0\""));
    assert!(written[".cox/kcl.mod.lock"].contains("git_tag = \"kcl-cox-v0.3.0\""));
}

#[test]
fn a_library_is_no_box_where_one_container_links_it_or_no_part_imports_it() {
    let said = json!({
        "roles": [{ "key": "crates/kit", "role": "shared_library", "why": "it is large" }],
        "libraries": { "kits": { "title": "Kits" } },
    });
    let small = Repo::new(
        "shop",
        &[
            ("Cargo.toml", "[workspace]\nmembers = [\"crates/*\"]\n"),
            (
                "crates/shopd/Cargo.toml",
                "[package]\nname = \"shopd\"\n\n[dependencies]\nkit = { path = \"../kit\" }\n",
            ),
            (
                "crates/shopd/src/main.rs",
                "use kit::Paper;\nfn main() {}\n",
            ),
            (
                "crates/till/Cargo.toml",
                "[package]\nname = \"till\"\n\n[dependencies]\nkit = { path = \"../kit\" }\n",
            ),
            ("crates/till/src/main.rs", "use kit::Paper;\nfn main() {}\n"),
            ("crates/kit/Cargo.toml", "[package]\nname = \"kit\"\n"),
            ("crates/kit/src/lib.rs", "pub struct Paper;\n"),
        ],
    );
    let problems = small.plan(&said, true).unwrap_err();
    assert_eq!(
        problems,
        [
            "`libraries.kits` names \"kits\", which is no id of a library that is a box. The \
             nearest are: kit"
                .to_owned(),
            "`roles` says `crates/kit` a \"shared_library\", and no part of a container imports \
             it: a library is drawn inside the containers whose parts use it, and only a \
             container that owns more than 40 source files has parts. Say \"library\" of it, \
             which leaves its code the system's"
                .to_owned(),
        ]
    );
    let alone = Repo::new(
        "shop",
        &[
            ("Cargo.toml", "[workspace]\nmembers = [\"crates/*\"]\n"),
            (
                "crates/shopd/Cargo.toml",
                "[package]\nname = \"shopd\"\n\n[dependencies]\nkit = { path = \"../kit\" }\n",
            ),
            ("crates/shopd/src/main.rs", "fn main() {}\n"),
            ("crates/kit/Cargo.toml", "[package]\nname = \"kit\"\n"),
            ("crates/kit/src/lib.rs", "pub struct Paper;\n"),
        ],
    );
    let problems = alone.plan(&kit_is_a_box(), true).unwrap_err();
    assert_eq!(
        problems[0],
        "`roles` says `crates/kit` a \"shared_library\", and `shopd` alone depends on it, so \
         its code is that container's: a library is a box where two or more containers link \
         it. Say \"library\" of it"
    );
    let program = json!({
        "roles": [{ "key": "crates/shopd", "role": "shared_library", "why": "it is large" }],
    });
    let problems = alone.plan(&program, true).unwrap_err();
    assert_eq!(
        problems[0],
        "`roles[0].role` is \"shared_library\" for `crates/shopd`: it is one of container, \
         library, part_of, left_out"
    );
}
