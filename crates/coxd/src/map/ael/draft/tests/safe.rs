//! That what a draft writes is sound and written over nobody's work:
//! ids that are each one component's, globs that take the files they
//! are for, what is left out around what is owned, the folders a draft
//! refuses to write in, and what the tool answers once it wrote.

use std::path::Path;

use serde_json::json;

use super::{Repo, ids, lines, owns, role, services, workspace};
use crate::map::ael::Workspace;
use crate::map::ael::draft::meaning::Role;
use crate::map::ael::draft::write::MARK;
use crate::map::ael::draft::{drafted, refused, told};
use crate::testing::{TempDir, run_git};

/// A workspace whose one server, `name`, has fifteen files of a type
/// each in each of the folders `folders` of its source, with `more`
/// beside it.
fn server(name: &str, folders: &[&str], more: &[(&str, &str)]) -> Repo {
    let mut files = vec![
        (
            "package.json".to_owned(),
            "{\"name\": \"shop\", \"private\": true, \"workspaces\": [\"apps/*\"]}".to_owned(),
        ),
        (
            format!("apps/{name}/package.json"),
            format!(
                "{{\"name\": \"@shop/{name}\", \"scripts\": {{\"start\": \"bun src/main.ts\"}}, \
                 \"dependencies\": {{\"pg\": \"^8\"}}}}"
            ),
        ),
        (
            format!("apps/{name}/src/main.ts"),
            "import { Pool } from \"pg\";\n\nnew Pool();\n".to_owned(),
        ),
    ];
    for folder in folders {
        for nth in 0..15 {
            let file = format!("apps/{name}/src/{folder}/f{nth}.ts");
            files.push((file, "export type One = 1;\n".to_owned()));
        }
    }
    let files = files.iter().map(|(path, text)| (&**path, &**text));
    let files: Vec<(&str, &str)> = files.chain(more.iter().copied()).collect();
    Repo::new("shop", &files)
}

/// The ids of the parts of the container `id` that `repo` has with
/// `meaning`.
fn parts(repo: &Repo, meaning: &serde_json::Value, id: &str) -> Vec<String> {
    let plan = repo.plan(meaning, true).unwrap();
    let parts = plan.parts[id].iter();
    parts.map(|part| part.named.id.clone()).collect()
}

#[test]
fn a_part_gives_way_to_a_store_a_container_and_a_person_of_its_id() {
    // The folder `db` of the server `api`, and the database of `api`.
    let repo = server("api", &["db", "menu", "orders"], &[]);
    let plan = repo.ruled();
    assert_eq!(ids(&plan, true), ["api_db"]);
    assert_eq!(
        parts(&repo, &json!({}), "api"),
        ["api_db_part", "api_menu", "api_orders"]
    );
    let written = repo.sound(&json!({}));
    assert!(
        written[".ael/parts/api.k"].contains("ael.Component(\"api_db_part\") {"),
        "{}",
        written[".ael/parts/api.k"]
    );

    // A person the meaning names keeps the id, as a store does.
    let staff = json!({ "people": [{ "id": "api_menu", "uses": [{ "to": "api" }] }] });
    assert_eq!(
        parts(&repo, &staff, "api"),
        ["api_db_part", "api_menu_part", "api_orders"]
    );
    repo.sound(&staff);

    // The folder `staff` of the server `hub`, and the server `hub-staff`.
    let beside = [
        (
            "apps/hub-staff/package.json",
            "{\"name\": \"@shop/hub-staff\", \"scripts\": {\"start\": \"bun main.ts\"}}",
        ),
        ("apps/hub-staff/main.ts", "console.log(1);\n"),
    ];
    let repo = server("hub", &["menu", "orders", "staff"], &beside);
    assert_eq!(ids(&repo.ruled(), false), ["hub", "hub_staff"]);
    assert_eq!(
        parts(&repo, &json!({}), "hub"),
        ["hub_menu", "hub_orders", "hub_staff_part"]
    );
    repo.sound(&json!({}));
}

#[test]
fn a_system_outside_gives_way_to_the_containers_that_have_its_ids() {
    let app = |name: &str| {
        format!("{{\"name\": \"@shop/{name}\", \"scripts\": {{\"start\": \"bun main.ts\"}}}}")
    };
    let repo = Repo::new(
        "shop",
        &[
            (
                "package.json",
                "{\"name\": \"shop\", \"private\": true, \"workspaces\": [\"apps/*\"]}",
            ),
            ("apps/web/package.json", &app("web")),
            (
                "apps/web/main.ts",
                "await fetch(\"https://shop.web.app/orders\");\n",
            ),
            ("apps/web-service/package.json", &app("web-service")),
            ("apps/web-service/main.ts", "console.log(1);\n"),
        ],
    );
    let plan = repo.ruled();
    assert_eq!(ids(&plan, false), ["web", "web_service"]);
    assert_eq!(plan.around[0].named.id, "web_service_2");
    assert_eq!(lines(&plan), ["web -> web_service_2"]);
    repo.sound(&json!({}));
}

#[test]
fn two_components_of_one_id_are_told_with_the_candidates_and_what_parts_them() {
    let twice = json!({ "people": [{ "id": "shop_app", "uses": [{ "to": "shop_app" }] }] });
    let refused = workspace().refused(&twice, true).unwrap_err();
    assert_eq!(
        refused.told(),
        [
            "the id `shop_app` is given to the container of `crates/shop` and to a person: \
             every component has an id of its own. The id of a person, and of an entry of \
             `outside` that takes one, is yours, so give it another. Two the rules made are \
             parted by a role in `roles` that makes one of them no box of its own, or by an \
             entry of `outside` that puts a system outside together with another under an id \
             you give"
        ]
    );
    // What is asked without a meaning tells the candidates with what is
    // wrong, for the agent to settle it by their keys.
    let asked = told::facts(&workspace().facts(), &Err(refused));
    let wrong = asked.find("- the id `shop_app` is given to").unwrap();
    let candidates = asked
        .find("- `crates/shop`: a program `shop`, starting at crates/shop/src/main.rs")
        .unwrap();
    assert!(wrong < candidates, "{asked}");
    assert!(
        asked.contains("Answer with `draft_map {\"meaning\": {...}}`"),
        "{asked}"
    );
}

#[test]
fn a_path_with_characters_a_glob_reads_is_written_as_itself() {
    let mut files = vec![
        (
            "package.json".to_owned(),
            "{\"name\": \"shop\", \"private\": true, \"workspaces\": [\"apps/*\"]}".to_owned(),
        ),
        (
            "apps/web/package.json".to_owned(),
            "{\"name\": \"@shop/web\", \"scripts\": {\"dev\": \"next dev\"}}".to_owned(),
        ),
    ];
    for nth in 0..25 {
        let page = "export interface Props {}\nexport default function Page() {}\n".to_owned();
        files.push((
            format!("apps/web/src/app/[locale]/p{nth}.tsx"),
            page.clone(),
        ));
        files.push((format!("apps/web/src/app/api/r{nth}.tsx"), page));
    }
    for folder in ["[old]", "c{d}", "e*f", "g?h"] {
        files.push((format!("{folder}/x.ts"), "export const x = 1;\n".to_owned()));
    }
    let files: Vec<(&str, &str)> = files
        .iter()
        .map(|(path, text)| (&**path, &**text))
        .collect();
    let repo = Repo::new("shop", &files);
    let written = repo.sound(&json!({}));
    assert!(
        written[".ael/parts/web.k"].contains(
            "impl.Bind(ref.component(\"web_locale\")) { owns = \
             [impl.glob(\"apps/web/src/app/[[]locale[]]/**\")] }"
        ),
        "{}",
        written[".ael/parts/web.k"]
    );
    let module = &written[".ael/kcl.mod"];
    for glob in ["[[]old[]]/**", "c[{]d[}]/**", "e[*]f/**", "g[?]h/**"] {
        assert!(module.contains(&format!("    \"{glob}\",\n")), "{module}");
    }
}

/// A repository whose root is a package of `manifest`, with a file and
/// a folder of its own, around a server in `apps/api`.
fn rooted(manifest: &str) -> Repo {
    Repo::new(
        "shop",
        &[
            ("package.json", manifest),
            ("index.js", "export const run = 1;\n"),
            ("helpers/wait.js", "export const wait = 1;\n"),
            (
                "apps/api/package.json",
                "{\"name\": \"@shop/api\", \"scripts\": {\"start\": \"node src/main.js\"}}",
            ),
            ("apps/api/src/main.js", "console.log(1);\n"),
        ],
    )
}

#[test]
fn a_root_package_left_out_leaves_out_only_what_no_container_owns() {
    // Left out by the rules, as its name says tests.
    let hinted = rooted("{\"name\": \"e2e-suite\", \"main\": \"index.js\"}");
    let plan = hinted.ruled();
    assert_eq!(role(&plan, "."), Role::LeftOut);
    assert_eq!(owns(&plan, "api"), ["apps/api"]);
    assert_eq!(plan.container("api").unwrap().files, 1);
    assert_eq!(plan.ignore, ["helpers", "index.js"]);
    let written = hinted.sound(&json!({}));
    assert!(
        written[".ael/kcl.mod"]
            .ends_with("ignore = [\n    \"helpers/**\",\n    \"index.js\",\n]\n"),
        "{}",
        written[".ael/kcl.mod"]
    );

    // Left out by the meaning.
    let tools = rooted("{\"name\": \"shop-kit\", \"main\": \"index.js\"}");
    assert_eq!(role(&tools.ruled(), "."), Role::Library);
    let left = json!({
        "roles": [{ "key": ".", "role": "left_out", "why": "only the tools of the repository" }],
    });
    let plan = tools.plan(&left, true).unwrap();
    assert_eq!(owns(&plan, "api"), ["apps/api"]);
    assert_eq!(plan.ignore, ["helpers", "index.js"]);
    tools.sound(&left);

    // With nothing owned in it, the root is left out whole.
    let alone = Repo::new(
        "shop",
        &[
            ("Cargo.toml", "[package]\nname = \"shop\"\n"),
            ("src/main.rs", "fn main() {}\n"),
        ],
    );
    let plan = alone.plan(&left, true).unwrap();
    assert_eq!(plan.ignore, ["."]);
}

#[test]
fn a_role_said_of_a_drivers_trace_is_the_role_of_the_store_it_reaches() {
    let outside = json!({
        "roles": [{
            "key": "apps/api#postgresql",
            "role": "outside",
            "why": "the database is the head office's",
        }],
    });
    let plan = services().plan(&outside, true).unwrap();
    assert_eq!(ids(&plan, true), Vec::<&str>::new());
    let around: Vec<(&str, Option<&str>)> = (plan.around.iter())
        .map(|one| (one.named.id.as_str(), one.icon.as_deref()))
        .collect();
    assert_eq!(around, [("api_db", Some("store")), ("stripe", None)]);
    assert!(lines(&plan).contains(&"admin -> api_db".to_owned()));
    let written = services().sound(&outside);
    assert!(
        written[".ael/system.k"].contains("ael.Component(\"api_db\") {\n    external = True"),
        "{}",
        written[".ael/system.k"]
    );
}

/// A workspace whose one program is named as a stand-in, and uses a
/// database and a system outside.
fn stand_in() -> Repo {
    Repo::new(
        "shop",
        &[
            (
                "package.json",
                "{\"name\": \"shop\", \"private\": true, \"workspaces\": [\"apps/*\"]}",
            ),
            (
                "apps/sim-gateway/package.json",
                "{\"name\": \"@shop/sim-gateway\", \"scripts\": {\"start\": \"bun src/main.ts\"}, \
                 \"dependencies\": {\"pg\": \"^8\", \"stripe\": \"^14\"}}",
            ),
            (
                "apps/sim-gateway/src/main.ts",
                "import { Pool } from \"pg\";\nimport Stripe from \"stripe\";\n\nnew Pool();\nnew \
                 Stripe(\"key\");\nawait fetch(\"https://api.acme.com/v1\");\n",
            ),
        ],
    )
}

#[test]
fn what_a_package_left_out_uses_is_left_out_until_the_package_is_a_container() {
    let plan = stand_in().ruled();
    let why = |key: &str| {
        let candidate = plan.candidates.iter().find(|one| one.key == key).unwrap();
        (candidate.role.clone(), candidate.why.as_str())
    };
    assert_eq!(role(&plan, "apps/sim-gateway"), Role::LeftOut);
    assert_eq!(
        why("apps/sim-gateway#postgresql"),
        (
            Role::LeftOut,
            "the package that uses the driver is left out"
        )
    );
    for key in ["outside:stripe", "outside:acme"] {
        assert_eq!(
            why(key),
            (Role::LeftOut, "only code that is left out says it")
        );
    }
    assert!(plan.containers.is_empty() && plan.around.is_empty());

    let made = json!({
        "roles": [{
            "key": "apps/sim-gateway",
            "role": "container",
            "why": "the gateway the shops of the pilot run",
        }],
    });
    let plan = stand_in().plan(&made, true).unwrap();
    assert_eq!(ids(&plan, false), ["sim_gateway"]);
    assert_eq!(ids(&plan, true), ["sim_gateway_db"]);
    assert_eq!(
        lines(&plan),
        [
            "sim_gateway -> acme",
            "sim_gateway -> sim_gateway_db",
            "sim_gateway -> stripe"
        ]
    );
    stand_in().sound(&made);
}

#[test]
fn a_program_beside_another_in_one_package_is_the_user_of_what_its_own_file_uses() {
    let repo = Repo::new(
        "depot",
        &[
            (
                "Cargo.toml",
                "[package]\nname = \"srv\"\n\n[dependencies]\nrusqlite = \"0.31\"\nstripe = \
                 \"0.1\"\n",
            ),
            ("src/main.rs", "fn main() {}\n"),
            (
                "src/bin/export.rs",
                "use rusqlite::Connection;\n\nfn main() {\n    let _ = \
                 stripe::Client::new(\"key\");\n}\n",
            ),
        ],
    );
    let plan = repo.ruled();
    assert_eq!(ids(&plan, false), ["srv", "export"]);
    assert_eq!(lines(&plan), ["export -> sqlite_db", "export -> stripe"]);
    assert!(
        plan.notes.iter().all(|note| !note.contains("share")),
        "{:#?}",
        plan.notes
    );
}

#[test]
fn the_evidence_of_a_line_is_a_line_the_file_has_in_the_code_of_its_start() {
    let daemon = json!({
        "key": "crates/shopd", "role": "container", "why": "runs as `shop --daemon`",
    });
    let line = |evidence: &str| {
        json!({
            "roles": [daemon],
            "lines": [{ "from": "shop_app", "to": "shopd", "evidence": evidence }],
        })
    };
    let wrong = |evidence: &str| workspace().plan(&line(evidence), true).unwrap_err();
    assert_eq!(
        wrong("crates/shop/src/main.rs:4"),
        ["`lines[0].evidence` names line 4 of crates/shop/src/main.rs, which has 3 lines"]
    );
    assert_eq!(
        wrong("crates/shop/src/main.rs:0"),
        ["`lines[0].evidence` names line 0 of crates/shop/src/main.rs, which has 3 lines"]
    );
    assert_eq!(
        wrong("xtask/src/main.rs:1"),
        [
            "`lines[0].evidence` is xtask/src/main.rs, which is none of the code of \
             `shop_app`: the evidence of a line is in a file its starting end owns, or in a \
             library that end depends on"
        ]
    );
    assert_eq!(
        wrong("crates/shop/src/main.rs:99999999999999999999999"),
        ["`lines[0].evidence` names line 99999999999999999999999 of \
             crates/shop/src/main.rs, which has 3 lines"]
    );
    // A library that is a container itself is that container's code.
    assert_eq!(
        wrong("crates/shopd/src/lib.rs:3"),
        [
            "`lines[0].evidence` is crates/shopd/src/lib.rs, which is the code of the \
             container `shopd`, and none of `shop_app`: the evidence of a line is in a file \
             its starting end owns, or in a library that end ships with, so draw the line \
             from `shopd`, or name the file of `shop_app` that starts the exchange"
        ]
    );
    let plan = workspace().plan(&line("crates/shop/src/main.rs:2"), true);
    assert!(lines(&plan.unwrap()).contains(&"shop_app -> shopd".to_owned()));

    // A library the starting end ships is its code.
    let shipped = json!({
        "outside": [{ "id": "agent" }],
        "lines": [{ "from": "shop_app", "to": "agent", "evidence": "crates/shopd/src/lib.rs:3" }],
    });
    let plan = workspace().plan(&shipped, true);
    assert!(lines(&plan.unwrap()).contains(&"shop_app -> agent".to_owned()));
}

/// A draft's files in the folder `root`, as they are named.
fn draft(root: &Path, files: &[(&str, &str)]) -> std::io::Result<()> {
    let files = files.iter();
    let files = files.map(|(path, text)| ((*path).to_owned(), (*text).to_owned()));
    crate::map::ael::draft::write::write(root, &files.collect())
}

#[test]
fn a_draft_that_cannot_be_written_whole_leaves_the_earlier_one_as_it_was() {
    let folder = TempDir::new();
    let earlier = [
        (".ael/containers.k", "earlier containers"),
        (".ael/kcl.mod", "earlier module"),
        (".cox/c4.k", "earlier roles"),
    ];
    draft(folder.path(), &earlier).unwrap();
    let before = kept(folder.path());

    // A file is where the folder of the parts would be, so that the
    // part cannot be written, after the files that come before it.
    std::fs::write(folder.path().join(".ael/parts"), "in the way").unwrap();
    let later = [
        (".ael/containers.k", "later containers"),
        (".ael/kcl.mod", "later module"),
        (".ael/parts/api.k", "later parts"),
        (".cox/c4.k", "later roles"),
    ];
    draft(folder.path(), &later).unwrap_err();
    std::fs::remove_file(folder.path().join(".ael/parts")).unwrap();
    assert_eq!(kept(folder.path()), before);

    draft(folder.path(), &later).unwrap();
    let written = kept(folder.path());
    let names: Vec<&str> = written.iter().map(|(path, _)| path.as_str()).collect();
    assert_eq!(
        names,
        [
            ".ael/containers.k",
            ".ael/kcl.mod",
            ".ael/parts/api.k",
            ".cox/c4.k"
        ]
    );
    assert!(written.iter().all(|(_, text)| text.starts_with("later ")));
}

#[cfg(unix)]
#[test]
fn a_file_whose_name_is_not_utf_8_is_no_fact_and_stops_no_draft() {
    use std::os::unix::ffi::OsStrExt as _;

    let repo = Repo::new(
        "shop",
        &[
            ("Cargo.toml", "[package]\nname = \"shop\"\n"),
            ("src/main.rs", "fn main() {}\n"),
        ],
    );
    let folder = repo.on_disk();
    let unread = std::ffi::OsStr::from_bytes(b"caf\xe9.rs");
    let source = folder.path().join("src").join(unread);
    // Some file systems, as a Mac's, take no such name: there is then
    // no such file to read past.
    if std::fs::write(source, "pub fn brew() {}\n").is_err() {
        return;
    }
    let facts = crate::map::ael::draft::facts::Facts::of(folder.path());
    assert_eq!(facts.sources, ["src/main.rs"]);
    assert_eq!(facts.files, ["Cargo.toml", "src/main.rs"]);

    let first = drafted(&Workspace::beside(folder.path()), &json!({}), true).unwrap();
    let stray = folder.path().join(".ael").join(unread).with_extension("k");
    std::fs::write(&stray, format!("{MARK}\n")).unwrap();
    let again = drafted(&Workspace::beside(folder.path()), &json!({}), true).unwrap();
    assert_eq!(again.files, first.files);
    assert!(!stray.exists());
}

#[test]
fn a_store_is_placed_where_the_meaning_says_and_one_it_adds_is_of_a_container() {
    let placed = json!({
        "stores": { "shop_app_db": { "place": { "id": "mac", "name": "The owner's Mac" } } },
    });
    let written = workspace().sound(&placed);
    assert!(
        written[".cox/c4.k"].contains(
            "cox.C4Role(cox.component(\"shop_app_db\")) {\n    role = \"container\"\n    icon \
             = \"store\"\n    place = \"mac\"\n    place_name = \"The owner's Mac\"\n}"
        ),
        "{}",
        written[".cox/c4.k"]
    );

    let named = json!({
        "stores": { "shop_app_db": { "place": { "id": "The owner's Mac", "name": "Mac" } } },
    });
    assert_eq!(
        workspace().plan(&named, true).unwrap_err(),
        [
            "`stores.shop_app_db.place.id` is \"The owner's Mac\": an id is snake_case, small \
             letters, digits and `_`, starting with a letter, as \"the_owner_s_mac\""
        ]
    );

    let of = json!({ "more_stores": [{ "of": "shopd", "kind": "files" }] });
    assert_eq!(
        workspace().plan(&of, true).unwrap_err(),
        [
            "`more_stores[0].of` names \"shopd\", which is no container's id. The nearest are: \
             shop_app"
        ]
    );
    let store = json!({ "more_stores": [{ "of": "shop_app_db", "kind": "files" }] });
    assert!(
        workspace().plan(&store, true).unwrap_err()[0]
            .starts_with("`more_stores[0].of` names \"shop_app_db\", which is no container's id"),
    );
}

/// Every file under `folder`, each by its path from it, with its text.
fn kept(folder: &Path) -> Vec<(String, String)> {
    fn walk(root: &Path, at: &Path, kept: &mut Vec<(String, String)>) {
        let Ok(entries) = std::fs::read_dir(at) else {
            return;
        };
        for entry in entries {
            let path = entry.unwrap().path();
            if path.is_dir() {
                walk(root, &path, kept);
            } else {
                let name = path.strip_prefix(root).unwrap().to_string_lossy();
                let text = std::fs::read_to_string(&path).unwrap_or_default();
                kept.push((name.into_owned(), text));
            }
        }
    }
    let mut kept = Vec::new();
    walk(folder, folder, &mut kept);
    kept.sort();
    kept
}

#[test]
fn a_specification_somebody_wrote_is_not_written_over_though_git_does_not_track_it() {
    let folder = super::module().on_disk();
    let own = "import ael\n\nael.Component(\"scan\") {}\n";
    for file in [".ael/system.k", ".ael/parts/server.k", ".ael/extra.k"] {
        let at = folder.path().join(file);
        std::fs::create_dir_all(at.parent().unwrap()).unwrap();
        std::fs::write(at, own).unwrap();
    }
    let before = kept(&folder.path().join(".ael"));
    let told = drafted(&Workspace::beside(folder.path()), &json!({}), true).unwrap_err();
    assert!(
        told.starts_with(
            "`.ael/extra.k` is no draft of `draft_map`'s, which starts each file it writes \
             with a comment that says so: somebody wrote it"
        ) && told.contains("`make_map`"),
        "{told}"
    );
    assert_eq!(refused(&Workspace::beside(folder.path())), Some(told));
    assert_eq!(kept(&folder.path().join(".ael")), before);
    assert!(!folder.path().join(".cox").exists());

    // A folder with no file of a draft's is somebody's too.
    let folder = super::module().on_disk();
    std::fs::create_dir(folder.path().join(".cox")).unwrap();
    std::fs::write(folder.path().join(".cox/kcl.mod"), "[package]\n").unwrap();
    let told = drafted(&Workspace::beside(folder.path()), &json!({}), true).unwrap_err();
    assert!(
        told.starts_with("`.cox/` is in the repository and holds no file `draft_map` wrote"),
        "{told}"
    );
    assert!(!folder.path().join(".ael").exists());
    assert_eq!(
        std::fs::read_to_string(folder.path().join(".cox/kcl.mod")).unwrap(),
        "[package]\n"
    );
}

#[test]
fn every_file_of_a_draft_that_holds_components_or_roles_starts_with_its_mark() {
    let folder = super::module().on_disk();
    drafted(&Workspace::beside(folder.path()), &json!({}), true).unwrap();
    for (name, text) in kept(&folder.path().join(".ael"))
        .into_iter()
        .chain(kept(&folder.path().join(".cox")))
    {
        if Path::new(&name).extension().is_some_and(|ext| ext == "k") {
            assert!(text.starts_with(&format!("{MARK}\nimport ")), "{name}");
        }
    }
    assert_eq!(refused(&Workspace::beside(folder.path())), None);
}

#[test]
fn a_specification_git_tracks_in_either_folder_is_refused() {
    let folder = super::module().on_disk();
    std::fs::create_dir(folder.path().join(".cox")).unwrap();
    std::fs::write(folder.path().join(".cox/c4.k"), "import cox\n").unwrap();
    run_git(folder.path(), &["add", ".cox"]).unwrap();
    let told = drafted(&Workspace::beside(folder.path()), &json!({}), true).unwrap_err();
    assert!(
        told.starts_with(
            "Git tracks files of `.ael/` or `.cox/` in the repository, as `.cox/c4.k`"
        ) && told.contains("`make_map`"),
        "{told}"
    );
    assert_eq!(
        std::fs::read_to_string(folder.path().join(".cox/c4.k")).unwrap(),
        "import cox\n"
    );
    assert!(!folder.path().join(".ael").exists());
}

#[test]
fn nothing_is_written_where_git_does_not_answer() {
    let folder = TempDir::new();
    let files = super::module().files;
    for (path, text) in &files {
        let at = folder.path().join(path);
        std::fs::create_dir_all(at.parent().unwrap()).unwrap();
        std::fs::write(at, text).unwrap();
    }
    std::fs::write(folder.path().join(".git"), "no repository\n").unwrap();
    let told = drafted(&Workspace::beside(folder.path()), &json!({}), true).unwrap_err();
    assert!(
        told.starts_with(
            "Git does not say which files of the repository it tracks, and `draft_map` writes \
             only where it knows that it writes over nothing committed: "
        ),
        "{told}"
    );
    assert!(!folder.path().join(".ael").exists());
    assert!(!folder.path().join(".cox").exists());
}

#[test]
fn a_draft_follows_no_symbolic_link_out_of_the_repository() {
    use std::os::unix::fs::symlink;
    let elsewhere = TempDir::new();
    std::fs::write(elsewhere.path().join("keep.k"), "theirs\n").unwrap();
    std::fs::write(elsewhere.path().join("c4.k"), "theirs\n").unwrap();
    let untouched = kept(elsewhere.path());

    let folder = super::module().on_disk();
    symlink(elsewhere.path(), folder.path().join(".cox")).unwrap();
    let told = drafted(&Workspace::beside(folder.path()), &json!({}), true).unwrap_err();
    assert!(
        told.starts_with("`.cox` is a symbolic link, and `draft_map` writes and removes files"),
        "{told}"
    );
    assert!(!folder.path().join(".ael").exists());

    // The folder of the parts of an earlier draft, and a file of one.
    let folder = super::module().on_disk();
    drafted(&Workspace::beside(folder.path()), &json!({}), true).unwrap();
    symlink(elsewhere.path(), folder.path().join(".ael/parts")).unwrap();
    let told = drafted(&Workspace::beside(folder.path()), &json!({}), true).unwrap_err();
    assert!(
        told.starts_with("`.ael/parts` is a symbolic link"),
        "{told}"
    );
    std::fs::remove_file(folder.path().join(".ael/parts")).unwrap();
    std::fs::remove_file(folder.path().join(".cox/c4.k")).unwrap();
    symlink(
        elsewhere.path().join("c4.k"),
        folder.path().join(".cox/c4.k"),
    )
    .unwrap();
    let told = drafted(&Workspace::beside(folder.path()), &json!({}), true).unwrap_err();
    assert!(told.starts_with("`.cox/c4.k` is a symbolic link"), "{told}");
    assert_eq!(kept(elsewhere.path()), untouched);
}

#[test]
fn a_draft_with_no_container_removes_the_containers_an_earlier_one_wrote() {
    let repo = Repo::new(
        "shop",
        &[
            ("Cargo.toml", "[package]\nname = \"shop\"\n"),
            ("src/main.rs", "fn main() {}\n"),
        ],
    );
    let folder = repo.on_disk();
    drafted(&Workspace::beside(folder.path()), &json!({}), true).unwrap();
    assert!(folder.path().join(".ael/containers.k").is_file());
    let left = json!({
        "roles": [{ "key": ".", "role": "left_out", "why": "a sample that ships nowhere" }],
    });
    let again = drafted(&Workspace::beside(folder.path()), &left, true).unwrap();
    assert!(!again.files.contains(&".ael/containers.k".to_owned()));
    assert!(!folder.path().join(".ael/containers.k").exists());
    assert!(folder.path().join(".ael/system.k").is_file());
}

#[test]
fn every_small_repository_is_written_with_ids_of_their_own_and_globs_that_take_files() {
    for repo in [
        workspace(),
        services(),
        super::module(),
        super::shared(),
        super::serving(),
    ] {
        repo.sound(&json!({}));
    }
    let daemon = json!({
        "roles": [{ "key": "crates/shopd", "role": "container", "why": "runs as `shop --daemon`" }],
        "people": [{ "id": "owner", "uses": [{ "to": "shop_app" }] }],
        "more_stores": [{ "of": "shopd", "kind": "files" }],
        "lines": [{ "from": "shop_app", "to": "shopd", "evidence": "crates/shop/src/main.rs:2" }],
    });
    workspace().sound(&daemon);
}

/// The path of the folder `to` from the folder this test runs in.
fn from_here(to: &Path) -> String {
    let here = std::env::current_dir().unwrap().canonicalize().unwrap();
    let to = to.canonicalize().unwrap();
    let up = "../".repeat(here.components().count() - 1);
    Path::new(&up)
        .join(to.strip_prefix("/").unwrap())
        .to_string_lossy()
        .into_owned()
}

#[test]
fn the_shell_writes_and_checks_a_repository_named_by_a_path_from_its_folder() {
    let kept = TempDir::new();
    crate::map::ael::tests::programs(kept.path());
    let folder = super::module().on_disk();
    let meaning = kept.path().join("meaning.json");
    std::fs::write(&meaning, "{}").unwrap();
    let path = from_here(folder.path());
    assert!(Path::new(&path).is_relative(), "{path}");
    let arguments = ["write", &path, meaning.to_str().unwrap(), "--defaults"];
    let told = crate::draft_map(&arguments.map(str::to_owned)).unwrap();

    // It answers what it wrote, then what the programs found of it: as
    // they stand in for `ael` and `kcl`, what they found of the shop.
    assert!(
        told.starts_with("Wrote the map of `")
            && told.contains(
                "`, 7 files: .ael/.gitignore, .ael/containers.k, .ael/kcl.mod, .ael/system.k, \
                 .cox/c4.k, .cox/kcl.mod, .cox/kcl.mod.lock.\nContainers: `migrate`, \
                 `server`.\nStores: `firestore_db`.\n"
            ),
        "{told}"
    );
    assert!(told.contains("pin/needs-update"), "{told}");
    assert!(!told.contains("does not read"), "{told}");
    let runs = std::fs::read_to_string(kept.path().join("log")).unwrap();
    let root = folder.path().canonicalize().unwrap();
    assert!(
        runs.lines().any(|run| run.starts_with("ael ")
            && run.contains("check")
            && Path::new(run.split(' ').nth(3).unwrap())
                .canonicalize()
                .unwrap()
                == root),
        "{runs}"
    );
    crate::map::ael::tools::on_this_thread(None);
}
