//! What is around the system, and the lines to it: the programs the
//! code starts as candidates outside, what crosses each line of a
//! system outside by itself, a person who uses the system through
//! something outside, and what the agent is told of each.

use serde_json::json;

use super::{Repo, lines, role, shared, workspace};
use crate::map::ael::draft::facts::OutsideKind;
use crate::map::ael::draft::meaning::Role;
use crate::map::ael::draft::plan::Plan;
use crate::map::ael::draft::{Drafted, told};

/// A crate that starts programs each way a Rust file does: by a name
/// in the call, by a name it works out, with the names it may be
/// beside; in its tests; and its own second program.
fn starting() -> Repo {
    let main = r##"use std::process::Command;

const SERVERS: [&str; 2] = ["gopls", "rust-analyzer"];
const LABELS: &str = r#"{ "quint": 1 }"#;

fn main() {
    let _ = Command::new("quint").arg("run").status();
    let _ = Command::new("sh").args(["-c", "true"]).status();
    let _ = Command::new("/usr/local/bin/Frobnicate").status();
    let _ = Command::new("gh").arg("pr").status();
    let _ = Command::new("depot-helper").status();
    let _ = Command::new("./scripts/seed.sh").status();
    let _ = "https://api.github.com/repos";
    for server in SERVERS {
        let _ = Command::new(server).status();
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn runs() {
        let _ = std::process::Command::new("docker").status();
    }
}
"##;
    Repo::new(
        "depot",
        &[
            ("Cargo.toml", "[package]\nname = \"depot\"\n"),
            ("src/main.rs", main),
            ("src/bin/depot-helper.rs", "fn main() {}\n"),
            (
                "src/labels.rs",
                "pub const SHOWN: [&str; 1] = [\"tailscale\"];\n",
            ),
            (
                "src/web/names.rs",
                "pub const SHOWN: [&str; 1] = [\"ollama\"];\n",
            ),
            (
                "src/main/servers.json",
                "{ \"clangd\": { \"command\": [\"clangd\"] } }\n",
            ),
        ],
    )
}

/// The programs `plan`'s candidate `key` is told to start, of `repo`.
fn started(repo: &Repo, key: &str) -> Vec<String> {
    let facts = repo.facts();
    let id = key.trim_start_matches("outside:");
    let traces = facts.outside.iter().filter(|trace| trace.of == id);
    let programs = traces.filter(|trace| trace.kind == OutsideKind::Program);
    programs.map(|trace| trace.value.clone()).collect()
}

/// Why `plan` gives the candidate `key` its role.
fn why<'p>(plan: &'p Plan, key: &str) -> &'p str {
    let candidate = plan.candidates.iter().find(|one| one.key == key);
    &candidate
        .unwrap_or_else(|| panic!("no candidate {key}"))
        .why
}

#[test]
fn the_programs_the_code_starts_are_candidates_outside_by_what_cox_knows_of_them() {
    let repo = starting();
    let facts = repo.facts();
    let keys: Vec<&str> = facts.outsiders.iter().map(|one| one.key.as_str()).collect();
    // A name in the call is a program; so is a name Cox knows another
    // product by, in the file that starts what it works out, beside it
    // or in a file of settings under it, but none a key or elsewhere.
    // What only the tests start, the repository's own program and a
    // file of its own are none.
    assert_eq!(
        keys,
        [
            "outside:frobnicate",
            "outside:github",
            "outside:language_server",
            "outside:quint",
            "outside:sh",
            "outside:tailscale",
        ]
    );
    assert_eq!(
        started(&repo, "outside:language_server"),
        ["clangd", "gopls", "rust-analyzer"]
    );
    assert_eq!(started(&repo, "outside:github"), ["gh"]);
    let quint = facts.outside.iter().find(|trace| trace.of == "quint");
    assert_eq!(quint.unwrap().files, ["src/main.rs:7"]);

    let plan = repo.ruled();
    assert_eq!(role(&plan, "outside:quint"), Role::Outside);
    assert_eq!(
        why(&plan, "outside:quint"),
        "the code starts `quint`, the Quint model checker, another product's that the system \
         needs at run time"
    );
    assert_eq!(role(&plan, "outside:sh"), Role::LeftOut);
    assert_eq!(
        why(&plan, "outside:sh"),
        "the code starts `sh`, a shell, which every program has under it"
    );
    assert_eq!(role(&plan, "outside:frobnicate"), Role::LeftOut);
    assert_eq!(
        why(&plan, "outside:frobnicate"),
        "the code starts `frobnicate`; say `outside` if it is another product's the system \
         needs at run time"
    );
    // The lines come from the container whose code starts each.
    assert_eq!(
        lines(&plan),
        [
            "depot_app -> github",
            "depot_app -> language_server",
            "depot_app -> quint",
            "depot_app -> tailscale"
        ]
    );
    let said = json!({
        "roles": [{ "key": "outside:frobnicate", "role": "outside", "why": "it renders the slips" }],
    });
    let plan = repo.plan(&said, true).unwrap();
    assert!(lines(&plan).contains(&"depot_app -> frobnicate".to_owned()));

    // They are told in a table of their own, the most started first.
    let told = told::facts(&facts, &Ok(repo.ruled()));
    let table = told.split_once("\nPrograms the code starts").unwrap().1;
    let table = table.split_once("\n\n").unwrap().0;
    let rows: Vec<&str> = table.lines().skip(1).collect();
    assert_eq!(
        rows,
        [
            "- `outside:language_server`: outside `language_server`: `clangd` `gopls` \
             `rust-analyzer`, a language server; 3, src/main/servers.json:1, depot_app",
            "- `outside:frobnicate`: left_out: `frobnicate`, not known to Cox; 1, \
             src/main.rs:9, depot_app",
            "- `outside:github`: outside `github`: `gh`, GitHub's command-line client; 1, \
             src/main.rs:10, depot_app",
            "- `outside:quint`: outside `quint`: `quint`, the Quint model checker; 1, \
             src/main.rs:7, depot_app",
            "- `outside:sh`: left_out: `sh`, a shell, which every program has under it; 1, \
             src/main.rs:8, depot_app",
            "- `outside:tailscale`: outside `tailscale`: `tailscale`, the client of a \
             Tailscale network; 1, src/labels.rs:1, depot_app",
        ]
    );
}

#[test]
fn a_program_is_told_from_each_languages_way_of_starting_one() {
    let repo = Repo::new(
        "yard",
        &[
            ("go.mod", "module example.com/yard\n\ngo 1.22\n"),
            (
                "main.go",
                "package main\n\nimport \"os/exec\"\n\nfunc main() {\n\t\
                 exec.CommandContext(ctx, \"podman\", \"run\")\n\texec.Command(\"cargo\", \
                 \"tree\")\n\texec.Command(name, args...)\n}\n",
            ),
            (
                "web/package.json",
                "{\"name\": \"web\", \"scripts\": {\"start\": \"node src/main.js\"}}",
            ),
            (
                "web/src/main.js",
                "import { spawn, execSync } from \"node:child_process\";\n\
                 spawn(\"ollama\", [\"serve\"]);\nexecSync(\"tailscale status --json\");\n\
                 db.exec(\"CREATE TABLE slips(id)\");\nBun.spawnSync([\"gh\", \"pr\"]);\n\
                 respawn(\"never\");\nexecSync(`${tool} run`);\n",
            ),
            (
                "web/src/report.py",
                "import subprocess\n\nsubprocess.run([\"java\", \"-jar\", \"report.jar\"])\n\
                 subprocess.check_output(\"docker ps\", shell=True)\n",
            ),
        ],
    );
    let facts = repo.facts();
    let programs = facts.outside.iter();
    let programs = programs.filter(|trace| trace.kind == OutsideKind::Program);
    let told: Vec<(&str, &str)> = programs
        .map(|trace| (trace.value.as_str(), trace.files[0].as_str()))
        .collect();
    assert_eq!(
        told,
        [
            ("cargo", "main.go:7"),
            ("docker", "web/src/report.py:4"),
            ("gh", "web/src/main.js:5"),
            ("java", "web/src/report.py:3"),
            ("ollama", "web/src/main.js:2"),
            ("podman", "main.go:6"),
            ("tailscale", "web/src/main.js:3"),
        ]
    );
}

#[test]
fn what_only_code_that_is_left_out_starts_is_left_out_and_told_in_a_line() {
    let mut repo = workspace();
    let tool = "use std::process::Command;\n\nfn main() {\n    let _ = \
                Command::new(\"cargo\").arg(\"build\").status();\n}\n";
    (repo.files).insert("xtask/src/main.rs".to_owned(), tool.to_owned());
    let plan = repo.ruled();
    assert_eq!(role(&plan, "outside:cargo"), Role::LeftOut);
    assert_eq!(
        why(&plan, "outside:cargo"),
        "only code that is left out says it"
    );
    let told = told::facts(&repo.facts(), &Ok(plan));
    assert!(
        told.contains("\n- and, started less or only by code that is left out: `outside:cargo`\n"),
        "{told}"
    );
}

/// What the written `.cox/c4.k` of `plan` says of the interface `id`.
fn profile(written: &str, id: &str) -> String {
    let start = format!("cox.BoundaryProfile(cox.interface(\"{id}\")) {{\n");
    let said = written.split_once(&start);
    let said = said.unwrap_or_else(|| panic!("no profile of {id}:\n{written}"));
    said.1.split_once("}\n").unwrap().0.to_owned()
}

#[test]
fn what_cannot_be_taken_back_is_said_of_one_callers_line_and_shows_on_that_line_alone() {
    let stores = json!({ "core_db": { "used_by": ["api"] } });
    let said = json!({
        "stores": stores,
        "outside": [{
            "of": ["outside:stripe"],
            "purpose": "Reads what was charged.",
            "interface": { "protocol": "HTTPS" },
            "from": ["helper", { "id": "api", "purpose": "Charges a card.", "irreversible": true }],
        }],
    });
    let repo = shared();
    let plan = repo.plan(&said, true).unwrap();
    let told: Vec<(&str, &str, bool)> = (plan.interfaces.iter())
        .map(|one| {
            let caller = one.callers.iter().next().unwrap();
            (one.named.id.as_str(), caller.as_str(), one.irreversible)
        })
        .collect();
    assert_eq!(
        told,
        [
            ("stripe_api", "helper", false),
            ("stripe_write_api", "api", true)
        ]
    );
    let line = |from: &str| {
        let mut to = plan.lines.iter().filter(|line| line.to == "stripe");
        let line = to.find(|line| line.from == from).unwrap();
        (line.purpose.as_str(), line.via.as_deref())
    };
    assert_eq!(line("api"), ("Charges a card.", Some("stripe_write_api")));
    assert_eq!(
        line("helper"),
        ("Reads what was charged.", Some("stripe_api"))
    );

    // The mark is written on the boundary of the caller that said it.
    let written = repo.sound(&said);
    let roles = &written[".cox/c4.k"];
    let marked = profile(roles, "stripe_write_api");
    assert!(
        marked.contains("from_comp = cox.component(\"api\")")
            && marked.contains("irreversible = True")
            && marked.contains("protocol = \"HTTPS\""),
        "{marked}"
    );
    let other = profile(roles, "stripe_api");
    assert!(
        other.contains("from_comp = cox.component(\"helper\")") && !other.contains("irreversible"),
        "{other}"
    );
    let containers = &written[".ael/system.k"];
    assert!(
        containers.contains(
            "implements = [ref.interface(\"stripe_api\"), ref.interface(\"stripe_write_api\")]"
        ),
        "{containers}"
    );
}

#[test]
fn what_cannot_be_taken_back_is_asked_of_which_caller_when_said_of_several() {
    let stores = json!({ "core_db": { "used_by": ["api"] } });
    let repo = shared();
    let of_all = json!({
        "stores": stores,
        "outside": [{
            "of": ["outside:stripe"],
            "from": ["api", "helper"],
            "interface": { "irreversible": true },
        }],
    });
    assert_eq!(
        repo.plan(&of_all, true).unwrap_err(),
        [
            "`outside[0].interface.irreversible` is said of all the lines of `stripe`, which \
             are with `api`, `helper`: say which caller's exchange cannot be taken back, as { \
             \"id\": \"<container id>\", \"irreversible\": true } in place of its id in `from` \
             or `to`, and take it out of `interface`. Reading, cloning or listing takes nothing \
             back"
        ]
    );

    // Of the one line a system outside has, it is that line's.
    let alone = json!({
        "stores": stores,
        "outside": [{
            "of": ["outside:stripe"],
            "from": ["api"],
            "interface": { "irreversible": true },
        }],
    });
    let plan = repo.plan(&alone, true).unwrap();
    assert_eq!(plan.interfaces.len(), 1);
    assert_eq!(plan.interfaces[0].named.id, "stripe_api");
    assert!(plan.interfaces[0].irreversible);

    // Each line that cannot be taken back has a boundary of its own,
    // and callers that differ otherwise are named by the caller.
    let both = json!({
        "stores": stores,
        "outside": [{
            "of": ["outside:stripe"],
            "from": [
                { "id": "api", "interface": { "irreversible": true, "sync": "async" } },
                { "id": "helper", "irreversible": true },
            ],
        }],
    });
    let plan = repo.plan(&both, true).unwrap();
    let ids: Vec<&str> = (plan.interfaces.iter())
        .map(|one| one.named.id.as_str())
        .collect();
    assert_eq!(ids, ["stripe_api", "stripe_helper_api"]);
    assert!(plan.interfaces.iter().all(|one| one.irreversible));

    // An entry that is neither an id nor such an object does not read.
    let unread = json!({ "outside": [{ "of": ["outside:stripe"], "from": [{ "of": "api" }] }] });
    let problems = repo.plan(&unread, true).unwrap_err();
    assert!(
        problems[0].contains(
            "an entry of `from` or `to` is a container's id, or an object { \"id\", \
             \"purpose\", \"irreversible\", \"interface\" }: unknown field `of`"
        ),
        "{problems:#?}"
    );
}

#[test]
fn a_person_uses_the_system_through_a_system_outside_that_calls_in() {
    let said = json!({
        "outside": [{ "id": "kiosk", "to": ["shop_app"] }],
        "people": [{ "id": "guest", "uses": [{ "to": "kiosk", "purpose": "Orders a meal." }] }],
    });
    let repo = workspace();
    let plan = repo.plan(&said, true).unwrap();
    let drawn = lines(&plan);
    assert!(
        drawn.contains(&"guest -> kiosk".to_owned())
            && drawn.contains(&"kiosk -> shop_app".to_owned()),
        "{drawn:#?}"
    );
    let written = repo.sound(&said);
    let system = &written[".ael/system.k"];
    assert!(
        system.contains(
            "uses = [ael.Use(ref.component(\"kiosk\")) { purpose = \"Orders a meal.\" }]"
        ),
        "{system}"
    );

    let nowhere = json!({ "people": [{ "id": "guest", "uses": [{ "to": "kitchen" }] }] });
    let problems = repo.plan(&nowhere, true).unwrap_err();
    assert!(
        problems[0].starts_with(
            "`people[0].uses[0].to` names \"kitchen\", which is no container's id, and no id \
             of a system outside. The nearest are: "
        ),
        "{problems:#?}"
    );
}

#[test]
fn what_was_written_names_what_is_left_out_of_the_map() {
    let repo = workspace();
    let mut plan = repo.ruled();
    let drafted = |plan: Plan| {
        told::written(&Drafted {
            plan,
            files: vec![".ael/system.k".to_owned()],
            crowded: Vec::new(),
        })
    };
    let told = drafted(plan.clone());
    assert!(
        told.contains(
            "\nLeft out of the map, 2 folders and files: `crates/shop-fake-agent`, `xtask`."
        ),
        "{told}"
    );
    plan.ignore = (0..32).map(|nth| format!("old/{nth:02}")).collect();
    let told = drafted(plan);
    assert!(
        told.contains("\nLeft out of the map, 32 folders and files: `old/00`, ")
            && told.contains(", `old/29`, and 2 more."),
        "{told}"
    );
}
