//! What the facts read of the files that are easy to read wrong:
//! compose files, Dockerfiles and Terraform, imports in lists, the tests
//! a file marks, and the manifests of Cargo, npm and Prisma.

use std::fmt::Write as _;

use serde_json::json;

use super::{Repo, ids, lines, role};
use crate::map::ael::Workspace;
use crate::map::ael::draft::facts::{DeploymentKind, Facts, StoreSource};
use crate::map::ael::draft::meaning::Role;
use crate::testing::run_git;

/// A Go module with the commands `names`, each in its folder of `cmd`.
fn commands(names: &[&str]) -> Vec<(String, String)> {
    let mut files = vec![(
        "go.mod".to_owned(),
        "module example.com/scan\n\ngo 1.22\n".to_owned(),
    )];
    for name in names {
        let main = "package main\n\nfunc main() {}\n".to_owned();
        files.push((format!("cmd/{name}/main.go"), main));
    }
    files
}

/// The repository `name` of `files` and of `more`.
fn repo(name: &'static str, files: &[(String, String)], more: &[(&str, &str)]) -> Repo {
    let files = files.iter().map(|(path, text)| (&**path, &**text));
    let files: Vec<(&str, &str)> = files.chain(more.iter().copied()).collect();
    Repo::new(name, &files)
}

/// The program the deployment `key` of `facts` runs.
fn program<'f>(facts: &'f Facts, key: &str) -> Option<&'f str> {
    let deployment = facts.deployments.iter().find(|one| one.key == key);
    let deployment = deployment.unwrap_or_else(|| panic!("no deployment {key}: {facts:#?}"));
    deployment.program.as_deref()
}

#[test]
fn a_compose_service_is_read_past_a_comment_and_an_anchor_after_its_name() {
    let compose = "services:\n  api: # the orders\n    build: .\n  db: &db\n    image: \
                   postgres:16 # pinned later\n  cache:\n    image: \"redis:7\"\n";
    let repo = repo(
        "scan",
        &commands(&["api"]),
        &[
            ("compose.yaml", compose),
            (
                "Dockerfile",
                "FROM golang\nRUN go build ./cmd/api\nCMD [\"/api\"]\n",
            ),
        ],
    );
    let facts = repo.facts();
    let stores: Vec<(&str, &str)> = (facts.stores.iter())
        .map(|store| (store.key.as_str(), store.engine.as_str()))
        .collect();
    assert_eq!(
        stores,
        [
            ("compose.yaml#cache", "redis"),
            ("compose.yaml#db", "postgresql")
        ]
    );
    let services = facts.deployments.iter();
    let services = services.filter(|one| one.kind == DeploymentKind::ComposeService);
    let services: Vec<&str> = services.map(|one| one.key.as_str()).collect();
    assert_eq!(services, ["compose.yaml#api"]);
    assert_eq!(program(&facts, "compose.yaml#api"), Some("cmd/api"));
    assert_eq!(ids(&repo.ruled(), true), ["redis_cache", "postgresql_db"]);
}

#[test]
fn a_compose_service_runs_what_the_dockerfile_it_builds_runs_and_no_other_of_that_folder() {
    let compose = "services:\n  api:\n    build: .\n  worker:\n    build:\n      context: .\n      \
                   dockerfile: Dockerfile.worker\n";
    let repo = repo(
        "scan",
        &commands(&["api", "worker"]),
        &[
            ("compose.yaml", compose),
            (
                "Dockerfile",
                "FROM golang AS build\nRUN go build -o /out/srv ./cmd/api\nFROM scratch\nCMD \
                 [\"/srv\"]\n",
            ),
            (
                "Dockerfile.worker",
                "FROM golang\nRUN go build ./cmd/worker\nENTRYPOINT [\"/worker\"]\n",
            ),
        ],
    );
    let facts = repo.facts();
    // The image is tied to the command its build names, where what it
    // starts is called otherwise.
    assert_eq!(program(&facts, "Dockerfile"), Some("cmd/api"));
    assert_eq!(program(&facts, "Dockerfile.worker"), Some("cmd/worker"));
    assert_eq!(program(&facts, "compose.yaml#api"), Some("cmd/api"));
    assert_eq!(program(&facts, "compose.yaml#worker"), Some("cmd/worker"));
}

/// Terraform that runs one command as a service and as a job a schedule
/// starts, with a job that migrates, and a bucket declared after a text
/// and a comment whose brackets do not pair.
const INFRASTRUCTURE: &str = r#"resource "google_cloud_run_v2_service" "web" {
  name = "scan-web"
  template {
    containers {
      args = ["serve"]
    }
  }
}

resource "google_cloud_run_v2_job" "sweep" {
  name = "scan-sweep"
  template {
    template {
      containers {
        args = ["sweep", "--all"]
      }
    }
  }
}

resource "google_cloud_run_v2_job" "migrate" {
  name = "scan-migrate"
}

resource "google_cloud_scheduler_job" "nightly" {
  name     = "nightly"
  schedule = "0 3 * * *"
  description = <<-EOT
    case "$1" in
      a) echo a ;;
    esac
  EOT
  http_target {
    uri = "https://run.googleapis.com/jobs/${google_cloud_run_v2_job.sweep.name}:run"
  }
}

// see (issue 3
/* and [this
   one */
resource "google_storage_bucket" "reports" {
  name = "scan-reports"
}
"#;

#[test]
fn terraform_is_read_past_a_text_and_a_comment_whose_brackets_do_not_pair() {
    let repo = repo(
        "scan",
        &commands(&["scan"]),
        &[("infra/main.tf", INFRASTRUCTURE)],
    );
    let facts = repo.facts();
    let stores: Vec<&str> = facts.stores.iter().map(|one| one.key.as_str()).collect();
    assert_eq!(stores, ["infra/main.tf#google_storage_bucket.reports"]);
    let StoreSource::Infra { name, line, .. } = &facts.stores[0].source else {
        panic!("{:?}", facts.stores[0]);
    };
    assert_eq!((name.as_str(), *line), ("scan-reports", 41));
}

#[test]
fn a_schedule_starts_the_job_it_names_and_a_job_that_migrates_only_prepares() {
    let repo = repo(
        "scan",
        &commands(&["scan"]),
        &[("infra/main.tf", INFRASTRUCTURE)],
    );
    let facts = repo.facts();
    let key = |resource: &str| format!("infra/main.tf#{resource}");
    let of = |resource: &str| {
        let key = key(resource);
        let found = facts.deployments.iter().find(|one| one.key == key);
        found
            .unwrap_or_else(|| panic!("no deployment {key}"))
            .clone()
    };
    let sweep = of("google_cloud_run_v2_job.sweep");
    assert_eq!(sweep.program.as_deref(), Some("cmd/scan"));
    assert_eq!(sweep.args, ["sweep", "--all"]);
    assert!(!sweep.prepares);
    assert!(of("google_cloud_run_v2_job.migrate").prepares);
    let nightly = of("google_cloud_scheduler_job.nightly");
    assert_eq!(nightly.kind, DeploymentKind::Scheduled);
    assert_eq!(nightly.starts, Some(sweep.key.clone()));
    assert_eq!(nightly.program.as_deref(), Some("cmd/scan"));

    // The service and the job are a container each, and the schedule
    // and the migration are of the first that runs their program.
    let plan = repo.ruled();
    assert_eq!(ids(&plan, false), ["sweep", "web"]);
    assert_eq!(role(&plan, &nightly.key), Role::PartOf(sweep.key.clone()));
    assert_eq!(
        role(&plan, &key("google_cloud_run_v2_job.migrate")),
        Role::PartOf(sweep.key.clone())
    );
    let sweep = plan.container("sweep").unwrap();
    assert_eq!(sweep.icon, "clock");
}

/// A crate of three folders of fifteen files each, whose folder `menu`
/// imports the two others as `imports` writes it.
fn listing(imports: &str) -> Repo {
    let mut files = vec![
        (
            "Cargo.toml".to_owned(),
            "[package]\nname = \"big\"\n".to_owned(),
        ),
        ("src/main.rs".to_owned(), "fn main() {}\n".to_owned()),
    ];
    for nth in 0..15 {
        let order = "pub struct Order;\n".to_owned();
        files.push((format!("src/orders/o{nth}.rs"), order));
        files.push((
            format!("src/stock/s{nth}.rs"),
            "pub fn count() {}\n".to_owned(),
        ));
        files.push((
            format!("src/menu/m{nth}.rs"),
            "pub struct Menu;\n".to_owned(),
        ));
    }
    files.push(("src/menu/all.rs".to_owned(), imports.to_owned()));
    repo("big_shop", &files, &[])
}

#[test]
fn an_import_of_a_list_in_braces_is_of_each_module_it_names() {
    let wanted = ["big_menu -> big_orders", "big_menu -> big_stock"];
    for imports in [
        "use crate::{orders::Order, stock};\n",
        "use crate::{\n    orders::{self, Order},\n    stock::count,\n};\n",
        "pub(crate) use crate::{\n    orders::Order, stock,\n};\npub struct All(Order);\n",
    ] {
        assert_eq!(lines(&listing(imports).ruled()), wanted, "{imports}");
    }
    // What follows the list is no part of it.
    let after = "use crate::{orders::Order};\nfn stock() {}\n";
    assert_eq!(lines(&listing(after).ruled()), ["big_menu -> big_orders"]);
}

#[test]
fn what_follows_the_declaration_of_a_files_tests_is_still_its_code() {
    let repo = Repo::new(
        "notes",
        &[
            ("Cargo.toml", "[package]\nname = \"notes\"\n"),
            (
                "src/main.rs",
                "#[cfg(test)]\nmod tests;\n\nconst AT: &str = \"https://api.acme.com/v1\";\n\n\
                 #[cfg(test)]\nconst STAND_IN: &str = \"https://api.widgets.io/v1\";\n\nfn \
                 main() {\n    let _ = \"https://api.gadgets.dev/v1\";\n}\n\n#[cfg(test)]\n\
                 #[expect(dead_code, reason = \"a test\")]\nmod more {\n    const AT: &str = \
                 \"https://api.sprockets.net/v1\";\n}\n",
            ),
        ],
    );
    let plan = repo.ruled();
    assert_eq!(role(&plan, "outside:acme"), Role::Outside);
    assert_eq!(role(&plan, "outside:gadgets"), Role::Outside);
    assert_eq!(role(&plan, "outside:widgets"), Role::LeftOut);
    assert_eq!(role(&plan, "outside:sprockets"), Role::LeftOut);
}

#[test]
fn a_crate_depended_on_for_one_target_alone_is_depended_on() {
    let repo = Repo::new(
        "shop",
        &[
            ("Cargo.toml", "[workspace]\nmembers = [\"crates/*\"]\n"),
            (
                "crates/till/Cargo.toml",
                "[package]\nname = \"till\"\n\n[target.'cfg(target_os = \
                 \"macos\")'.dependencies]\ntill-mac = { path = \"../till-mac\" }\n",
            ),
            ("crates/till/src/main.rs", "fn main() {}\n"),
            (
                "crates/till-mac/Cargo.toml",
                "[package]\nname = \"till-mac\"\n\n[dependencies]\nrusqlite = \"0.31\"\n",
            ),
            (
                "crates/till-mac/src/lib.rs",
                "use rusqlite::Connection;\n\npub fn open() {}\n",
            ),
        ],
    );
    let facts = repo.facts();
    let till = facts.package("crates/till").unwrap();
    assert_eq!(till.depends_on, ["crates/till-mac"]);
    let plan = repo.ruled();
    assert_eq!(role(&plan, "crates/till-mac#sqlite"), Role::Container);
    assert_eq!(lines(&plan), ["till -> till_db"]);
}

/// A package that reaches its database through Prisma, with `schema`
/// as its schema, where it has one.
fn prisma(schema: Option<&str>) -> Repo {
    let mut files = vec![
        (
            "package.json",
            "{\"name\": \"api\", \"scripts\": {\"start\": \"node src/main.js\"}, \
             \"dependencies\": {\"@prisma/client\": \"^5\"}}",
        ),
        (
            "src/main.js",
            "import { PrismaClient } from \"@prisma/client\";\n\nnew PrismaClient();\n",
        ),
    ];
    files.extend(schema.map(|schema| ("prisma/schema.prisma", schema)));
    Repo::new("orders", &files)
}

#[test]
fn the_database_prisma_reaches_is_the_one_its_schema_names() {
    let engines = |repo: &Repo| -> Vec<String> {
        let stores = repo.facts().stores;
        stores.into_iter().map(|store| store.key).collect()
    };
    assert_eq!(engines(&prisma(None)), [".#sql"]);
    let schema = |provider: &str| {
        format!(
            "generator client {{\n  provider = \"prisma-client-js\"\n}}\n\ndatasource db {{\n  \
             provider = \"{provider}\"\n  url      = env(\"DATABASE_URL\")\n}}\n"
        )
    };
    assert_eq!(engines(&prisma(Some(&schema("sqlite")))), [".#sqlite"]);
    assert_eq!(
        engines(&prisma(Some(&schema("postgresql")))),
        [".#postgresql"]
    );
    let written = prisma(Some(&schema("sqlite"))).written(&json!({}));
    assert!(
        written[".ael/containers.k"].contains("runtime = \"sqlite\""),
        "{}",
        written[".ael/containers.k"]
    );
}

#[test]
fn a_folder_of_a_packages_source_is_its_code_whatever_it_is_called_but_its_tests() {
    let call = |host: &str| format!("export const at = \"https://{host}/v1\";\n");
    let repo = Repo::new(
        "agent",
        &[
            (
                "package.json",
                "{\"name\": \"agent\", \"scripts\": {\"start\": \"node src/main.js\"}}",
            ),
            ("src/main.js", "import \"./tools/weather.js\";\n"),
            ("src/tools/weather.js", &call("api.weather.com")),
            ("src/__tests__/stand_in.js", &call("api.acme.com")),
            ("scripts/seed.js", &call("api.seeds.io")),
        ],
    );
    let plan = repo.ruled();
    assert_eq!(role(&plan, "outside:weather"), Role::Outside);
    assert_eq!(lines(&plan), ["agent_app -> weather"]);
    for key in ["outside:acme", "outside:seeds"] {
        let candidate = plan.candidates.iter().find(|one| one.key == key).unwrap();
        assert_eq!(candidate.role, Role::LeftOut);
        assert_eq!(
            candidate.why,
            "only comments, documents, tests or a developer's tools name its hosts"
        );
    }
}

#[test]
fn the_root_of_a_workspace_that_starts_its_own_program_is_a_package() {
    let root = |start: &str| {
        format!(
            "{{\"name\": \"shop\", \"workspaces\": [\"packages/*\"], \"scripts\": {{\"start\": \
             \"node {start}\"}}}}"
        )
    };
    let files = |start: &str| {
        vec![
            ("package.json".to_owned(), root(start)),
            ("src/server.js".to_owned(), "console.log(1);\n".to_owned()),
            (
                "packages/api/package.json".to_owned(),
                "{\"name\": \"@shop/api\", \"scripts\": {\"start\": \"node src/main.js\"}}"
                    .to_owned(),
            ),
            (
                "packages/api/src/main.js".to_owned(),
                "console.log(2);\n".to_owned(),
            ),
        ]
    };
    let own = repo("shop", &files("src/server.js"), &[]);
    let plan = own.ruled();
    assert_eq!(role(&plan, "."), Role::Container);
    assert_eq!(ids(&plan, false), ["shop_app", "api"]);
    assert_eq!(plan.ignore, Vec::<String>::new());

    // What it starts of a package of the workspace is that package's.
    let another = repo("shop", &files("packages/api/src/main.js"), &[]);
    let plan = another.ruled();
    assert!(another.facts().package("").is_none());
    assert_eq!(ids(&plan, false), ["api"]);
    assert_eq!(plan.ignore, ["src"]);
}

#[test]
fn the_facts_of_a_tree_are_the_same_whichever_of_its_files_git_tracks() {
    let command = "package main\n\nfunc main() {}\n";
    let repo = Repo::new(
        "scan",
        &[
            ("go.mod", "module example.com/scan\n"),
            ("cmd/api/a.go", command),
            ("cmd/api/b.go", command),
            ("cmd/api/z.go", command),
        ],
    );
    let folder = repo.on_disk();
    let before = Facts::of(folder.path());
    assert_eq!(before.programs[0].entry, "cmd/api/a.go");
    run_git(folder.path(), &["add", "cmd/api/a.go", "cmd/api/b.go"]).unwrap();
    let after = Facts::of(folder.path());
    assert_eq!(after.files, before.files);
    assert_eq!(
        serde_json::to_string(&after).unwrap(),
        serde_json::to_string(&before).unwrap()
    );
}

#[test]
fn a_worktree_is_drafted_under_the_name_of_its_repositorys_own_folder() {
    let folder = crate::testing::TempDir::new();
    let own = folder.path().join("shop");
    super::module().put(&own);
    run_git(&own, &["add", "-A"]).unwrap();
    run_git(&own, &["commit", "--quiet", "-m", "first"]).unwrap();
    let worktree = folder.path().join("feat-new-page");
    let at = worktree.to_str().unwrap();
    run_git(&own, &["worktree", "add", "--quiet", at]).unwrap();
    assert_eq!(Facts::of(&own).name, "shop");
    assert_eq!(Facts::of(&worktree).name, "shop");
    let drafted =
        crate::map::ael::draft::drafted(&Workspace::beside(&worktree), &json!({}), true).unwrap();
    assert_eq!(drafted.plan.system.id, "shop");
    let module = std::fs::read_to_string(worktree.join(".ael/kcl.mod")).unwrap();
    assert!(module.contains("name = \"shop\""), "{module}");
}

#[test]
fn a_folder_whose_name_makes_no_id_is_drafted_as_the_system() {
    let folder = crate::testing::TempDir::new();
    let own = folder.path().join("\u{53d7}\u{6ce8}");
    super::module().put(&own);
    let drafted =
        crate::map::ael::draft::drafted(&Workspace::beside(&own), &json!({}), true).unwrap();
    assert_eq!(drafted.plan.system.id, "system");
    let system = std::fs::read_to_string(own.join(".ael/system.k")).unwrap();
    assert!(system.contains("ael.Component(\"system\") {"), "{system}");
    let containers = std::fs::read_to_string(own.join(".ael/containers.k")).unwrap();
    assert!(
        containers.contains("parent = ref.component(\"system\")"),
        "{containers}"
    );
}

#[test]
fn a_host_is_kept_whatever_its_labels_look_like_but_a_shard_and_an_address() {
    let hosts = [
        "https://api.x.com/2/tweets",
        "https://astral.sh/uv/install.sh",
        "https://api.2c2p.com/payment",
        "https://a.tile.openstreetmap.org/1/2/3.png",
        "http://10.0.0.7:8080/health",
        "http://a.b/placeholder",
        "https://raw.config.json/x",
    ];
    let quoted: Vec<String> = hosts.iter().map(|host| format!("\"{host}\"")).collect();
    let main = format!("fn main() {{\n    let _ = [{}];\n}}\n", quoted.join(", "));
    let repo = Repo::new(
        "pay",
        &[
            ("Cargo.toml", "[package]\nname = \"pay\"\n"),
            ("src/main.rs", &main),
        ],
    );
    let facts = repo.facts();
    let told: Vec<(&str, &str)> = (facts.outside.iter())
        .map(|trace| (trace.value.as_str(), trace.of.as_str()))
        .collect();
    assert_eq!(
        told,
        [
            ("api.2c2p.com", "n2c2p"),
            ("api.x.com", "x"),
            ("astral.sh", "astral")
        ]
    );
}

#[test]
fn a_go_file_that_no_build_takes_is_no_program() {
    let generator = |constraint: &str| {
        let text = format!("{constraint}\n\npackage main\n\nfunc main() {{}}\n");
        let mut files = commands(&["scan"]);
        files.push(("gen.go".to_owned(), text));
        repo("scan", &files, &[]).facts()
    };
    let entry = |facts: &Facts, key: &str| {
        let program = facts.programs.iter().find(|one| one.key == key);
        program.map(|program| program.entry.clone())
    };
    for constraint in ["//go:build ignore", "// +build ignore"] {
        let facts = generator(constraint);
        assert_eq!(entry(&facts, "."), None, "{constraint}");
        assert_eq!(
            entry(&facts, "cmd/scan").as_deref(),
            Some("cmd/scan/main.go")
        );
    }
    let built = generator("//go:build linux");
    assert_eq!(entry(&built, ".").as_deref(), Some("gen.go"));
}

/// The infrastructure of one program run as the services `names`, with
/// the job `job` beside them.
fn deployed(names: &[&str], job: &str) -> Repo {
    let mut infrastructure = String::new();
    for name in names {
        let label = name.rsplit('-').next().unwrap();
        write!(
            infrastructure,
            "resource \"google_cloud_run_v2_service\" \"{label}\" {{\n  name = \"{name}\"\n  \
             template {{\n    containers {{\n      args = [\"serve-{label}\"]\n    }}\n  }}\n}}\n\n"
        )
        .unwrap();
    }
    writeln!(
        infrastructure,
        "resource \"google_cloud_run_v2_job\" \"migrate\" {{\n  name = \"{job}\"\n}}"
    )
    .unwrap();
    repo(
        "scan",
        &commands(&["scan"]),
        &[("infra/main.tf", &infrastructure)],
    )
}

#[test]
fn a_job_that_prepares_is_of_the_container_its_name_carries_or_else_of_the_nearest() {
    let key = |resource: &str| format!("infra/main.tf#{resource}");
    let job = key("google_cloud_run_v2_job.migrate");
    let candidate = |repo: &Repo| {
        let plan = repo.ruled();
        let found = plan.candidates.iter().find(|one| one.key == job);
        let found = found.unwrap();
        (found.role.clone(), found.why.clone())
    };

    let carried = deployed(&["scan-web", "scan-web-admin"], "scan-web-admin-migrate");
    assert_eq!(
        candidate(&carried),
        (
            Role::PartOf(key("google_cloud_run_v2_service.admin")),
            "run once at each deployment to prepare another, as a migration does, and its name \
             carries that of `scan-web-admin`"
                .to_owned()
        )
    );

    let nearest = deployed(&["scan-api-public", "scan-worker"], "scan-api-migrate");
    assert_eq!(
        candidate(&nearest),
        (
            Role::PartOf(key("google_cloud_run_v2_service.public")),
            "run once at each deployment to prepare another, as a migration does: neither its \
             name nor a store says which, so it is of `scan-api-public`, whose name is the \
             nearest of those run from the same image. Say another in `roles` if it prepares \
             that one"
                .to_owned()
        )
    );
}
