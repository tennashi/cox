//! The maps, drawn from the indexes a fake indexer writes: a script that
//! counts its runs, writes the index rust-analyzer wrote of a small crate
//! `shop` (see `cox_map::scip`), and waits or fails as the test says.
//! The map is the one the shop's `.ael/` declares (see
//! [`crate::map::ael::tests::Shop`]), whose component `orders` owns the
//! crate's code.

use std::path::{Path, PathBuf};

use super::cache::Key;
use super::indexers::{Indexer, Program};
use super::*;
use crate::map::ael::tests::{Shop, inspected_with};
use crate::testing::{TempDir, run_git, waits};

/// The shop's map, as its project names it.
const MAP: &str = "shop/ael";

/// The index rust-analyzer wrote of `src/lib.rs` of a crate `shop`, and
/// that file.
const FIXTURE: &str = concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/../cox-map/src/scip/fixtures/cart-rust.scip"
);
const LIB: &str = include_str!("../../../cox-map/src/scip/fixtures/cart-rust.txt");

/// What a test's fake indexer does, and the maps that run it.
struct Fake {
    /// Where its runs are counted, a line each (see [`Run`]).
    runs: PathBuf,
    /// While this file is there, it waits.
    gate: PathBuf,
    /// While this file is there, it fails.
    fail: PathBuf,
    maps: Maps,
    /// Where it, its runs and its indexes are.
    folder: TempDir,
}

impl Fake {
    fn new() -> Self {
        Self::with(|indexer| indexer)
    }

    /// The fake indexer, as `change` changes it.
    fn with(change: impl FnOnce(Indexer) -> Indexer) -> Self {
        let folder = TempDir::new();
        let runs = folder.join("runs");
        let gate = folder.join("gate");
        let fail = folder.join("fail");
        let script = folder.join("fake-indexer");
        std::fs::write(
            &script,
            format!(
                "#!/bin/sh\n\
                 if [ \"$1\" = --version ]; then echo 'fake 1.0'; exit 0; fi\n\
                 echo \"$(pwd)|$(head -c 40 src/lib.rs | tr '\\n' ' ')|$(ls -d deps */*/deps 2>/dev/null | tr '\\n' ' ')|$$|$*\" >> '{runs}'\n\
                 while [ -f '{gate}' ]; do sleep 0.02; done\n\
                 if [ -f '{fail}' ]; then echo 'warming up' >&2; echo 'the shop is closed' >&2; exit 3; fi\n\
                 cp '{FIXTURE}' \"$1\"\n",
                runs = runs.display(),
                gate = gate.display(),
                fail = fail.display(),
            ),
        )
        .unwrap();
        let mut permissions = std::fs::metadata(&script).unwrap().permissions();
        std::os::unix::fs::PermissionsExt::set_mode(&mut permissions, 0o755);
        std::fs::set_permissions(&script, permissions).unwrap();
        let indexer = change(Indexer {
            name: "fake".to_owned(),
            language: "Rust".to_owned(),
            markers: vec!["Cargo.toml".to_owned()],
            unless: Vec::new(),
            members: None,
            program: Program::Path(script.display().to_string()),
            args: vec!["{out}".to_owned()],
            config: None,
            needs: Vec::new(),
            borrows: None,
        });
        std::fs::create_dir_all(folder.join("scratch")).unwrap();
        let maps = Maps::new(
            folder.join("cache"),
            Some(folder.join("scratch")),
            vec![indexer],
        );
        Self {
            runs,
            gate,
            fail,
            maps,
            folder,
        }
    }

    /// Its runs so far.
    fn runs(&self) -> Vec<Run> {
        std::fs::read_to_string(&self.runs)
            .unwrap_or_default()
            .lines()
            .map(|line| {
                let parts: Vec<&str> = line.split('|').collect();
                Run {
                    folder: parts[0].to_owned(),
                    lib: parts[1].to_owned(),
                    deps: parts[2].split_whitespace().any(|deps| deps == "deps"),
                    member_deps: parts[2]
                        .split_whitespace()
                        .filter(|deps| *deps != "deps")
                        .map(str::to_owned)
                        .collect(),
                    pid: parts[3].parse().unwrap(),
                    args: parts[4].split_whitespace().map(str::to_owned).collect(),
                }
            })
            .collect()
    }

    /// Its runs, once there are `count` of them.
    fn runs_when(&self, count: usize) -> Vec<Run> {
        waits::until("the fake indexer runs", || self.runs().len() >= count);
        self.runs()
    }

    /// What the fake indexer's index of the head of the repository in
    /// `root` is kept by.
    fn key_of(root: &Path, without: bool) -> Key {
        Key {
            commit: run_git(root, &["rev-parse", "HEAD"])
                .unwrap()
                .trim()
                .to_owned(),
            within: String::new(),
            indexer: "fake".to_owned(),
            version: "fake 1.0".to_owned(),
            without,
        }
    }

    /// The shop's map, of the project in `root`, as soon as no index of
    /// it is being made.
    fn settled(&self, root: &Path) -> Told {
        let mut told = None;
        waits::until("the indexes are made", || {
            let now = self.maps.told(root, Some(MAP), false);
            let settled = now.state != State::Indexing;
            told = Some(now);
            settled
        });
        told.unwrap()
    }
}

/// A run of the fake indexer: the folder it ran in, what `src/lib.rs`
/// began with there, whether `deps` was there, and in which of the
/// folders there, its process, and its arguments.
#[derive(Debug, PartialEq, Eq)]
struct Run {
    folder: String,
    lib: String,
    deps: bool,
    member_deps: Vec<String>,
    pid: libc::pid_t,
    args: Vec<String>,
}

/// Whether the process `pid` runs.
fn alive(pid: libc::pid_t) -> bool {
    // SAFETY: signal 0 only asks whether the process is there.
    unsafe { libc::kill(pid, 0) == 0 }
}

/// The shop with the crate committed in its repository, as the commit
/// says, and its component `orders` owning the crate's code.
fn shop() -> (Shop, String) {
    let shop = Shop::new();
    let owning = inspected_with(|id, found| {
        if id == "orders" {
            found["impl_binding"] = serde_json::json!({ "owns": ["src/**"] });
        }
    });
    shop.answers("inspect.json", &owning);
    shop.write("Cargo.toml", "[package]\nname = \"shop\"\n");
    shop.write("src/lib.rs", LIB);
    // Each shop's commit its own, as two of the same code, made in the
    // same second, would be one.
    shop.write("README.md", &shop.root().display().to_string());
    let first = commit(&shop.repository(), "the crate");
    // Read here, with the programs this thread reads with: a thread that
    // asks for the map later is told what was read.
    assert_eq!(shop.ael().read().bundle.as_ref().err(), None);
    (shop, first)
}

/// Commits all in `folder` as `message`, and answers the commit.
fn commit(folder: &Path, message: &str) -> String {
    run_git(folder, &["add", "-A"]).unwrap();
    run_git(folder, &["commit", "-q", "--allow-empty", "-m", message]).unwrap();
    run_git(folder, &["rev-parse", "HEAD"])
        .unwrap()
        .trim()
        .to_owned()
}

#[test]
fn a_map_is_drawn_from_the_index_of_the_commit_checked_out() {
    let fake = Fake::new();
    let (shop, first) = shop();
    let root = shop.root();

    let told = fake.maps.told(root, Some(MAP), false);
    assert_eq!(told.state, State::Indexing);
    assert!(matches!(told.indexes[0].state, IndexState::Indexing { .. }));
    assert_eq!(told.indexes[0].commit.as_deref(), Some(first.as_str()));
    assert_eq!(told.indexes[0].drawn, None);
    // The boxes and lines `.ael/` declares are there before any index.
    let map = told.map.unwrap();
    assert_eq!(map.top.center, "shop");
    assert!(map.types.is_empty());

    let told = fake.settled(root);
    assert_eq!(told.state, State::Ready);
    assert!(told.whole);
    assert_eq!(told.name.as_deref(), Some(MAP));
    assert_eq!(told.file, Some(shop.repository().join(".ael")));
    // As the stage's bar finds them, to show the Map.
    assert_eq!(list(root), told.maps);
    let indexed = &told.indexes[0];
    assert_eq!(indexed.state, IndexState::Ready);
    assert_eq!(indexed.directory, "directories/shop");
    assert_eq!(indexed.language.as_deref(), Some("Rust"));
    assert_eq!(indexed.indexer.as_deref(), Some("fake"));
    assert_eq!(indexed.drawn.as_deref(), Some(first.as_str()));
    let map = told.map.unwrap();
    assert_eq!(map.types["shop/Cart"].owner, "orders");
    // The paths are the project's, through the repository's directory.
    assert_eq!(map.types["shop/Cart"].file, "directories/shop/src/lib.rs");

    // Asked again at the same commit, and by another run of coxd, it is
    // not indexed again.
    assert_eq!(fake.maps.told(root, Some(MAP), false).state, State::Ready);
    let again = Maps::new(
        fake.folder.join("cache"),
        Some(fake.folder.join("scratch")),
        fake.maps.0.indexers.clone(),
    );
    assert_eq!(again.told(root, Some(MAP), false).state, State::Ready);
    assert_eq!(fake.runs().len(), 1);
}

#[test]
fn what_changed_falls_on_the_boxes_and_types_whose_files_it_is_in() {
    let fake = Fake::new();
    let (shop, _) = shop();
    let (root, repo) = (shop.root(), shop.repository());
    assert_eq!(fake.settled(root).changed, BTreeMap::new());

    let lib = format!("{LIB}\n/// More.\npub fn more() {{}}\n");
    std::fs::write(repo.join("src/lib.rs"), lib).unwrap();
    std::fs::write(repo.join("README.md"), "Another\n").unwrap();
    let told = fake.settled(root);
    let changed = Changed {
        files: 1,
        added: 3,
        removed: 0,
    };
    // The box that owns the file, the box it is inside of, and the type
    // the file has; the README no box owns falls on none.
    assert_eq!(
        told.changed,
        BTreeMap::from([
            ("core".to_owned(), changed),
            ("orders".to_owned(), changed),
            ("shop".to_owned(), changed),
            ("shop/Cart".to_owned(), changed),
        ])
    );
    // Not committed, the change is not indexed.
    assert_eq!(fake.runs().len(), 1);
}

#[test]
fn a_new_commit_is_indexed_again_drawn_from_the_last_meanwhile() {
    let fake = Fake::new();
    let (shop, first) = shop();
    let (root, repo) = (shop.root(), shop.repository());
    assert_eq!(fake.settled(root).state, State::Ready);

    std::fs::write(repo.join("README.md"), "The shop.\n").unwrap();
    let second = commit(&repo, "second");
    std::fs::write(&fake.gate, "").unwrap();
    let told = fake.maps.told(root, Some(MAP), false);
    assert_eq!(told.state, State::Indexing);
    assert_eq!(told.indexes[0].commit.as_deref(), Some(second.as_str()));
    assert_eq!(told.indexes[0].drawn.as_deref(), Some(first.as_str()));
    assert!(told.map.unwrap().types.contains_key("shop/Cart"));

    std::fs::remove_file(&fake.gate).unwrap();
    let told = fake.settled(root);
    assert_eq!(told.state, State::Ready);
    assert_eq!(told.indexes[0].drawn.as_deref(), Some(second.as_str()));
    assert_eq!(fake.runs().len(), 2);
}

#[test]
fn a_commit_is_indexed_once_however_often_it_is_asked_for() {
    let fake = Fake::new();
    let (shop, _) = shop();
    let root = shop.root();
    std::fs::write(&fake.gate, "").unwrap();
    let asking: Vec<_> = (0..4)
        .map(|_| {
            let maps = fake.maps.clone();
            let root = root.to_path_buf();
            std::thread::spawn(move || maps.told(&root, Some(MAP), false).state)
        })
        .collect();
    for asked in asking {
        assert_eq!(asked.join().unwrap(), State::Indexing);
    }
    assert_eq!(fake.maps.told(root, None, false).state, State::Indexing);
    std::fs::remove_file(&fake.gate).unwrap();
    assert_eq!(fake.settled(root).state, State::Ready);
    assert_eq!(fake.runs().len(), 1);
}

#[test]
fn the_code_indexed_is_the_commits_not_what_is_not_committed() {
    let fake = Fake::new();
    let (shop, _) = shop();
    let (root, repo) = (shop.root(), shop.repository());
    std::fs::write(repo.join("src/lib.rs"), "// Not committed.\n").unwrap();
    let told = fake.settled(root);
    assert_eq!(told.state, State::Ready);
    let runs = fake.runs();
    assert!(runs[0].lib.contains("/// Holds the items."), "{runs:?}");
    assert!(
        !runs[0].folder.starts_with(&root.display().to_string()),
        "{runs:?}"
    );
    // The map shows the code's text as committed.
    let cart = &told.map.unwrap().types["shop/Cart"];
    assert_eq!(cart.doc, "Holds the items.");
}

#[test]
fn a_failed_index_is_told_why_and_made_again_only_when_asked() {
    let fake = Fake::new();
    let (shop, _) = shop();
    let root = shop.root();
    std::fs::write(&fake.fail, "").unwrap();
    let told = fake.settled(root);
    assert_eq!(told.state, State::Incomplete);
    let IndexState::Failed { reason } = &told.indexes[0].state else {
        panic!("not failed: {told:?}");
    };
    assert!(reason.contains("fake failed"), "{reason}");
    assert!(reason.contains("the shop is closed"), "{reason}");
    assert!(told.map.unwrap().types.is_empty());

    assert_eq!(fake.settled(root).state, State::Incomplete);
    assert_eq!(fake.runs().len(), 1);

    std::fs::remove_file(&fake.fail).unwrap();
    assert_eq!(fake.maps.told(root, Some(MAP), true).state, State::Indexing);
    assert_eq!(fake.settled(root).state, State::Ready);
    assert_eq!(fake.runs().len(), 2);
}

#[test]
fn what_the_checkout_has_that_the_commit_does_not_is_read_once_there() {
    let fake = Fake::with(|indexer| Indexer {
        borrows: Some(("deps".to_owned(), "deps is not installed".to_owned())),
        ..indexer
    });
    let (shop, _) = shop();
    let (root, repo) = (shop.root(), shop.repository());
    let told = fake.settled(root);
    assert_eq!(told.state, State::Ready);
    assert_eq!(
        told.indexes[0].note.as_deref(),
        Some("deps is not installed")
    );

    // Installed, not committed: the same commit is indexed again, with it.
    std::fs::create_dir_all(repo.join("deps")).unwrap();
    assert_eq!(
        fake.maps.told(root, Some(MAP), false).state,
        State::Indexing
    );
    let told = fake.settled(root);
    assert_eq!(told.indexes[0].note, None);
    let runs = fake.runs();
    assert_eq!(runs.len(), 2);
    assert!(!runs[0].deps, "{runs:?}");
    assert!(runs[1].deps, "{runs:?}");
}

#[test]
fn the_members_of_a_repository_are_indexed_in_one_run_at_its_top() {
    let fake = Fake::with(|indexer| Indexer {
        members: Some(indexers::Members::GoWork),
        args: vec!["{out}".to_owned(), "./{member}/...".to_owned()],
        borrows: Some(("deps".to_owned(), "deps is not installed".to_owned())),
        ..indexer
    });
    let (shop, _) = shop();
    let (root, repo) = (shop.root(), shop.repository());
    // The crate's code at the top, for the fake index's paths to be
    // those of files; what says a crate is there, in the members only.
    std::fs::remove_file(repo.join("Cargo.toml")).unwrap();
    for member in ["apps/till", "apps/empty", "packages/cart"] {
        std::fs::create_dir_all(repo.join(member)).unwrap();
        std::fs::write(repo.join(member).join("notes.md"), member).unwrap();
    }
    for member in ["apps/till", "packages/cart"] {
        std::fs::write(repo.join(member).join("Cargo.toml"), "[package]\n").unwrap();
    }
    std::fs::write(
        repo.join("go.work"),
        "use (\n\t./apps/till\n\t./apps/empty\n\t./packages/cart\n)\n",
    )
    .unwrap();
    commit(&repo, "members");
    // Installed in one member, not committed.
    std::fs::create_dir_all(repo.join("deps")).unwrap();
    std::fs::create_dir_all(repo.join("packages/cart/deps")).unwrap();

    let told = fake.settled(root);
    assert_eq!(told.state, State::Ready, "{:?}", told.indexes);
    assert_eq!(told.indexes.len(), 1);
    assert!(told.map.unwrap().types.contains_key("shop/Cart"));
    let runs = fake.runs();
    assert_eq!(runs.len(), 1, "{runs:?}");
    assert!(runs[0].folder.ends_with("/code"), "{runs:?}");
    assert_eq!(
        runs[0].args[1..],
        ["./apps/till/...", "./packages/cart/..."],
        "the members that hold a crate, from the top"
    );
    assert!(runs[0].deps);
    assert_eq!(runs[0].member_deps, ["packages/cart/deps"]);
}

#[test]
fn a_missing_indexer_is_told_with_how_to_get_it() {
    let fake = Fake::with(|indexer| Indexer {
        needs: vec![(
            "no-such-program-for-cox".to_owned(),
            "install it from example.com".to_owned(),
        )],
        ..indexer
    });
    let (shop, _) = shop();
    let root = shop.root();
    let told = fake.maps.told(root, Some(MAP), false);
    assert_eq!(told.state, State::Incomplete);
    let IndexState::Missing { how } = &told.indexes[0].state else {
        panic!("not missing: {told:?}");
    };
    assert!(
        how.contains("no-such-program-for-cox is not on Cox's PATH"),
        "{how}"
    );
    assert!(how.contains("example.com"), "{how}");
    // The map still has the boxes and lines `.ael/` declares.
    let map = told.map.unwrap();
    assert_eq!(map.top.center, "shop");
    assert!(map.levels["core"].parts.contains_key("orders"));
    assert!(map.types.is_empty());
    assert_eq!(fake.runs(), []);
}

#[test]
fn code_no_indexer_reads_or_not_committed_is_told() {
    let fake = Fake::new();
    let shop = Shop::new();
    let (root, repo) = (shop.root(), shop.repository());
    // No commit, as before the first: its files are there to add.
    run_git(&repo, &["update-ref", "-d", "HEAD"]).unwrap();
    let told = fake.maps.told(root, Some(MAP), false);
    assert_eq!(told.state, State::Incomplete);
    assert!(matches!(
        told.indexes[0].state,
        IndexState::Uncommitted { .. }
    ));

    commit(&repo, "the shop, and no crate");
    let told = fake.maps.told(root, Some(MAP), false);
    assert_eq!(
        told.indexes[0].state,
        IndexState::Unknown {
            known: vec!["Rust".to_owned()]
        }
    );
    assert!(told.map.unwrap().types.is_empty());
}

#[test]
fn a_map_named_without_its_repository_is_the_one_map_of_that_name() {
    let fake = Fake::new();
    let shop = Shop::new();
    let root = shop.root();

    let told = fake.maps.told(root, Some("ael"), false);
    assert_eq!(told.name.as_deref(), Some(MAP));
    assert!(told.problems.is_empty(), "{:?}", told.problems);

    let copied = std::process::Command::new("cp")
        .arg("-R")
        .arg(shop.repository())
        .arg(root.join("directories/stall"))
        .status()
        .unwrap();
    assert!(copied.success());
    let told = fake.maps.told(root, Some("ael"), false);
    let names: Vec<&str> = told.maps.iter().map(|map| map.name.as_str()).collect();
    assert_eq!(names, [MAP, "stall/ael"]);
    assert_eq!(told.name, None);
    assert_eq!(told.state, State::None);
    assert_eq!(told.problems, ["the project has no map `ael`"]);
}

#[test]
fn a_map_that_does_not_read_or_is_not_there_is_told_why() {
    let fake = Fake::new();
    let shop = Shop::new();
    let root = shop.root();
    shop.answers("inspect.json", "{");
    let told = fake.maps.told(root, Some("nowhere"), false);
    assert_eq!(told.state, State::None);
    assert_eq!(told.problems, ["the project has no map `nowhere`"]);

    let told = fake.maps.told(root, None, false);
    assert_eq!(told.name.as_deref(), Some(MAP));
    assert_eq!(told.state, State::Invalid);
    assert_ne!(told.problems, [] as [&str; 0]);
    assert_eq!(told.map, None);
    assert_eq!(fake.runs(), []);
    let json: serde_json::Value = serde_json::from_str(&told.json(&Part::default())).unwrap();
    assert_eq!(json["state"], "invalid");
}

#[test]
fn how_a_map_stands_is_told_as_json() {
    let fake = Fake::new();
    let (shop, _) = shop();
    let root = shop.root();
    let told = fake.settled(root);
    let json: serde_json::Value = serde_json::from_str(&told.json(&Part::default())).unwrap();
    assert_eq!(json["state"], "ready");
    assert_eq!(json["name"], MAP);
    assert_eq!(json["indexes"][0]["state"], "ready");
    assert_eq!(json["indexes"][0]["indexer"], "fake");
    assert_eq!(json["map"]["top"]["center"], "shop");
    assert!(json["map"]["types"]["shop/Cart"].is_object());
}

#[test]
fn a_page_is_told_the_map_without_its_types_details_and_each_as_it_asks() {
    let fake = Fake::new();
    let (shop, _) = shop();
    let root = shop.root();
    let told = fake.settled(root);
    let json: serde_json::Value = serde_json::from_str(&told.json(&Part::default())).unwrap();
    let cart = &json["map"]["types"]["shop/Cart"];
    assert_eq!(cart["box"], "orders");
    assert_eq!(cart["functions"], serde_json::Value::Null);
    assert_eq!(cart["uses"], serde_json::Value::Null);

    let detail = told.json(&Part::Type("shop/Cart".to_owned()));
    let detail: serde_json::Value = serde_json::from_str(&detail).unwrap();
    assert_eq!(detail["tag"], json["tag"]);
    assert_eq!(detail["type"]["id"], "shop/Cart");
    assert!(detail["type"]["functions"].is_array());
    assert!(detail["to"].is_object());

    let none = told.json(&Part::Type("shop/Nothing".to_owned()));
    let none: serde_json::Value = serde_json::from_str(&none).unwrap();
    assert_eq!(none, serde_json::json!({ "tag": json["tag"] }));
}

/// What `told` tells a page of the code of `key`.
fn code_of(told: &Told, key: &str) -> serde_json::Value {
    let mut json: serde_json::Value =
        serde_json::from_str(&told.json(&Part::Code(key.to_owned()))).unwrap();
    assert_eq!(json["tag"].as_str(), told.tag.as_deref());
    json.as_object_mut().unwrap().remove("tag");
    json
}

#[test]
fn what_follows_from_a_function_or_from_the_code_at_a_place_is_told_in_its_order() {
    const FILE: &str = "directories/shop/src/lib.rs";
    let fake = Fake::new();
    let (shop, _) = shop();
    let told = fake.settled(shop.root());
    let flow = |keys: &[&str], places: &[String]| -> serde_json::Value {
        let part = Part::Flow {
            keys: keys.iter().map(|&key| key.to_owned()).collect(),
            places: places.to_vec(),
        };
        serde_json::from_str(&told.json(&part)).unwrap()
    };
    let (root, items) = ("shop/Cart::add", "shop/Cart.items");
    let asked = flow(&[root, items], &[]);
    assert_eq!(asked["tag"].as_str(), told.tag.as_deref());
    assert_eq!(
        asked["roots"],
        serde_json::json!([{ "asked": root, "key": root, "node": "shop/Cart" }, { "asked": items }]),
        "a field is no function"
    );
    let write = |key: &str, name: &str, line: u32, nth: usize| serde_json::json!({ "key": key, "node": "shop/Cart", "name": name, "line": line, "nth": nth, "writes": true });
    let add = &asked["functions"][root];
    assert_eq!(
        (&add["node"], &add["name"], &add["file"]),
        (
            &serde_json::json!("shop/Cart"),
            &serde_json::json!("add"),
            &serde_json::json!(FILE)
        )
    );
    assert_eq!(
        add["steps"],
        serde_json::json!([
            write(items, "items", 10, 0),
            write("shop/Cart.count", "count", 11, 1)
        ])
    );

    let at = |line: usize| format!("{FILE}:{line}");
    let places = [at(10), at(3), at(99), "src/none.rs:1".to_owned()];
    let asked = flow(&[], &places);
    assert_eq!(
        asked["roots"],
        serde_json::json!([
            { "asked": at(10), "key": root, "node": "shop/Cart" },
            { "asked": at(3), "node": "shop/Cart" },
            { "asked": at(99) },
            { "asked": "src/none.rs:1" },
        ])
    );
    assert_eq!(asked["functions"].as_object().unwrap().len(), 1);
}

#[test]
fn the_code_of_a_function_is_told_as_it_is_on_disk_now() {
    const ADD: &str = "shop/Cart::add";
    let fake = Fake::new();
    let (shop, _) = shop();
    let (root, repo) = (shop.root(), shop.repository());
    let lib = repo.join("src/lib.rs");
    let mut as_indexed = code_of(&fake.settled(root), ADD);
    // A method is colored as what it is within its type.
    let colors = as_indexed["code"][0]["colors"].take();
    assert_eq!(colors.as_array().map(Vec::len), Some(5));
    assert_eq!(colors[0], serde_json::json!([[4, 33, "comment"]]));
    assert_eq!(colors[1][0], serde_json::json!([4, 7, "keyword"]));
    let lines: Vec<&str> = LIB.lines().skip(7).take(5).collect();
    let path = root.join("directories/shop/src/lib.rs");
    let name = |line: u32, nth: usize, key: &str| serde_json::json!({ "line": line, "from": 13, "to": 18, "key": key, "nth": nth });
    assert_eq!(
        as_indexed,
        serde_json::json!({ "code": [{
            "path": path,
            "file": "directories/shop/src/lib.rs",
            "line": 8,
            "lines": lines,
            "colors": null,
            "of": 5,
            "names": [name(10, 0, "shop/Cart.items"), name(11, 1, "shop/Cart.count")],
            "changed": false,
        }] })
    );
    // A field has none, nor has what the map has not.
    let none = serde_json::json!({ "code": [] });
    for key in ["shop/Cart.items", "shop/Cart::none", "shop/None"] {
        assert_eq!(code_of(&fake.settled(root), key), none, "{key}");
    }

    // What came before it, committed since the index, moves it; what
    // changed in it, not committed, is told, and leads nowhere.
    std::fs::write(&fake.gate, "").unwrap();
    let before = format!("//! A shop.\n\n{LIB}");
    std::fs::write(&lib, &before).unwrap();
    commit(&repo, "documented");
    let grown = before.replace("+= 1;", "+= 1;\n        self.count += 0;");
    std::fs::write(&lib, grown.replace("+= 1;", "+= 2;")).unwrap();
    let told = fake.maps.told(root, Some(MAP), false);
    assert_eq!(told.state, State::Indexing);
    let code = &code_of(&told, ADD)["code"][0];
    assert_eq!(
        (code["line"].as_u64(), code["of"].as_u64()),
        (Some(10), Some(6))
    );
    assert_eq!(code["changed"], true);
    assert_eq!(code["lines"][3], "        self.count += 2;");
    assert_eq!(code["lines"][4], "        self.count += 0;");
    assert_eq!(
        code["names"],
        serde_json::json!([name(12, 0, "shop/Cart.items")])
    );

    // One too long is cut, and says how long it is.
    let long = before.replace("+= 1;", &"+= 1;\n".repeat(2000));
    std::fs::write(&lib, long).unwrap();
    let code = &code_of(&told, ADD)["code"][0];
    assert_eq!(code["lines"].as_array().unwrap().len(), 1500);
    assert_eq!(code["colors"].as_array().unwrap().len(), 1500);
    assert_eq!(code["of"], 2005);
    let long = before.replace("+= 1;", &format!("+= 1; // {}\n", "-".repeat(300_000)));
    std::fs::write(&lib, long).unwrap();
    let code = &code_of(&told, ADD)["code"][0];
    assert_eq!(code["lines"].as_array().unwrap().len(), 3);
    assert_eq!(code["of"], 6);

    let why = |told: &Told| {
        let told = code_of(told, ADD);
        assert_eq!(told["code"], serde_json::json!([]));
        told["why"].as_str().unwrap().to_owned()
    };
    let file = "directories/shop/src/lib.rs";
    std::fs::write(&lib, LIB.lines().take(6).collect::<Vec<_>>().join("\n")).unwrap();
    assert_eq!(
        why(&told),
        format!("Its lines are gone from {file} since the map was drawn.")
    );
    std::fs::write(&lib, b"\xff\xfe").unwrap();
    assert_eq!(why(&told), format!("{file} is not text."));
    std::fs::remove_file(&lib).unwrap();
    assert_eq!(why(&told), format!("{file} is gone."));
    std::fs::write(&lib, LIB).unwrap();
    let mut told = told;
    let gone = "0123456789012345678901234567890123456789";
    told.commits = Arc::new(BTreeMap::from([(file.to_owned(), Arc::from(gone))]));
    let git = why(&told);
    assert!(
        git.starts_with(&format!("Git cannot tell what changed in {file}: ")),
        "{git}"
    );
    std::fs::remove_file(&fake.gate).unwrap();
}

#[test]
fn the_code_of_a_type_is_told_with_its_functions() {
    let fake = Fake::new();
    let (shop, _) = shop();
    let told = fake.settled(shop.root());
    let mut code = code_of(&told, "shop/Cart");
    // Its `impl` is right after it.
    let colors = code["code"][0]["colors"].take();
    let lines: Vec<&str> = LIB.lines().collect();
    assert_eq!(colors.as_array().unwrap().len(), lines.len());
    let name = |line: u32, nth: usize, key: &str| serde_json::json!({ "line": line, "from": 13, "to": 18, "key": key, "nth": nth });
    assert_eq!(
        code,
        serde_json::json!({ "code": [{
            "path": shop.repository().join("src/lib.rs"),
            "file": "directories/shop/src/lib.rs",
            "line": 1,
            "lines": lines,
            "colors": null,
            "of": lines.len(),
            "names": [name(10, 0, "shop/Cart.items"), name(11, 1, "shop/Cart.count")],
            "changed": false,
        }] })
    );
}

#[test]
fn each_excerpt_of_a_type_is_told_as_it_is_on_disk_now() {
    const TILL: &str = "impl Cart {\n    fn pay(self) {}\n}\n";
    let fake = Fake::new();
    let (shop, _) = shop();
    let (root, repo) = (shop.root(), shop.repository());
    let write = |file: &str, text: &str| std::fs::write(repo.join(file), text).unwrap();
    write("src/till.rs", TILL);
    let at = commit(&repo, "a till");
    // The cart in three excerpts: itself, what it does, and what a till does
    // with it.
    let mut told = fake.settled(root);
    let of = |file: &str| format!("directories/shop/src/{file}.rs");
    let excerpt = |file: &str, from: u32, to: u32| cox_map::generated::Excerpt {
        file: of(file),
        written: cox_map::generated::Written {
            from,
            to,
            names: Vec::new(),
        },
    };
    let mut map = Generated::clone(told.map.as_ref().unwrap());
    map.types.get_mut("shop/Cart").unwrap().code = vec![
        excerpt("lib", 1, 5),
        excerpt("lib", 7, 13),
        excerpt("till", 1, 3),
    ];
    told.map = Some(Arc::new(map));
    let mut commits = BTreeMap::clone(&told.commits);
    commits.insert(of("till"), Arc::from(at.as_str()));
    told.commits = Arc::new(commits);
    // Of each excerpt, its file, its first line, how many lines are told of
    // how many, and whether it changed.
    let code = || -> Vec<(String, u64, usize, u64, bool)> {
        let told = code_of(&told, "shop/Cart");
        assert_eq!(told["why"], serde_json::Value::Null);
        let shown = |shown: &serde_json::Value| {
            let lines = shown["lines"].as_array().unwrap().len();
            // Those told are colored, each.
            let colors = shown["colors"].as_array().map_or(0, Vec::len);
            assert_eq!(colors, lines);
            (
                shown["file"].as_str().unwrap().to_owned(),
                shown["line"].as_u64().unwrap(),
                lines,
                shown["of"].as_u64().unwrap(),
                shown["changed"].as_bool().unwrap(),
            )
        };
        told["code"].as_array().unwrap().iter().map(shown).collect()
    };
    let (lib, till) = (of("lib"), of("till"));
    let same = (till.clone(), 1, 3, 3, false);
    assert_eq!(
        code(),
        [
            (lib.clone(), 1, 5, 5, false),
            (lib.clone(), 7, 7, 7, false),
            same.clone()
        ]
    );

    // What came before moves them, and what changed in one is of it alone.
    let moved = format!("//! A shop.\n\n{LIB}");
    write("src/lib.rs", &moved.replace("+= 1;", "+= 1;\n\n"));
    assert_eq!(
        code(),
        [
            (lib.clone(), 3, 5, 5, false),
            (lib.clone(), 9, 9, 9, true),
            same.clone()
        ]
    );

    // A change over what is between two of them is told once.
    let over = LIB.replace(
        "    count: usize,\n}\n\nimpl Cart {\n",
        "// Gone.\n// Too.\n",
    );
    assert_ne!(over, LIB);
    write("src/lib.rs", &over);
    assert_eq!(
        code(),
        [
            (lib.clone(), 1, 5, 5, true),
            (lib.clone(), 6, 6, 6, true),
            same.clone()
        ]
    );

    // The lines a page is told are of all of them, in their order: one there
    // is no room for says how many it has.
    let long = |lines: usize| LIB.replace("+= 1;", &"+= 1;\n".repeat(lines));
    write("src/lib.rs", &long(1487));
    let told_of = |second: u64, third: usize| {
        [
            (lib.clone(), 1, 5, 5, false),
            (lib.clone(), 7, 1495 - third, second, true),
            (till.clone(), 1, third, 3, false),
        ]
    };
    assert_eq!(code(), told_of(1494, 1));
    write("src/lib.rs", &long(3000));
    assert_eq!(code(), told_of(3007, 0));

    // One that is gone, or whose file is, leaves the others.
    let (cart, _) = LIB.split_once("\nimpl Cart").unwrap();
    write("src/lib.rs", cart);
    assert_eq!(code(), [(lib.clone(), 1, 5, 5, false), same.clone()]);
    std::fs::remove_file(repo.join("src/lib.rs")).unwrap();
    assert_eq!(code(), [same]);
    std::fs::remove_file(repo.join("src/till.rs")).unwrap();
    assert_eq!(
        code_of(&told, "shop/Cart"),
        serde_json::json!({ "code": [], "why": format!("{lib} is gone.") })
    );
}

#[test]
fn a_page_that_has_the_map_is_told_the_rest_alone() {
    let fake = Fake::new();
    let (shop, _) = shop();
    let root = shop.root();
    let seen = |tag: &str| Part::Outline {
        seen: Some(tag.to_owned()),
    };
    let mut told = fake.settled(root);
    let full = told.json(&Part::default());
    let json: serde_json::Value = serde_json::from_str(&full).unwrap();
    let tag = json["tag"].as_str().unwrap().to_owned();
    assert_eq!(tag.len(), 16);
    assert_eq!(told.json(&seen("0123456789abcdef")), full);

    // What changed in the code changes; the map does not.
    told.changed.insert(
        "shop".to_owned(),
        super::Changed {
            files: 1,
            added: 2,
            removed: 3,
        },
    );
    let rest = told.json(&seen(&tag));
    assert!(rest.len() < full.len() / 2, "{rest}");
    let rest: serde_json::Value = serde_json::from_str(&rest).unwrap();
    assert_eq!(rest["tag"], tag.as_str());
    assert_eq!(rest["map"], serde_json::Value::Null);
    assert_eq!(rest["changed"]["shop"]["added"], 2);
    assert_eq!(rest["state"], "ready");
    assert_eq!(rest["indexes"][0]["state"], "ready");

    // The same map drawn again has the same tag.
    assert_eq!(fake.settled(root).tag.as_deref(), Some(tag.as_str()));

    // A map that changed is told whole, with its new tag.
    let renamed = inspected_with(|id, found| {
        if id == "orders" {
            found["impl_binding"] = serde_json::json!({ "owns": ["src/**"] });
            found["entity"]["title"] = "Basket".into();
        }
    });
    shop.answers("inspect.json", &renamed);
    shop.specify(".ael/renamed.k", "");
    let other = fake.settled(root);
    assert_ne!(other.tag.as_deref(), Some(tag.as_str()));
    let other: serde_json::Value = serde_json::from_str(&other.json(&seen(&tag))).unwrap();
    assert_eq!(other["map"]["nodes"]["orders"]["name"], "Basket");

    // A type's detail, which the outline leaves out, changes the tag too.
    let mut map = Generated::clone(told.map.as_ref().unwrap());
    assert_eq!(super::tag_of(&map), tag);
    map.types.get_mut("shop/Cart").unwrap().doc.push('!');
    assert_ne!(super::tag_of(&map), tag);

    // No map, no tag: all of it.
    told.map = None;
    told.tag = None;
    let none = told.json(&seen(&tag));
    assert!(!none.contains("\"tag\""));
}

#[test]
fn two_indexes_of_one_commit_made_at_once_keep_apart() {
    let fake = Fake::with(|indexer| Indexer {
        borrows: Some(("deps".to_owned(), "deps is not installed".to_owned())),
        ..indexer
    });
    let (shop, _) = shop();
    let root = shop.root();
    // Another checkout of the same commit, with what the indexer borrows.
    let other = shop.worktree("other");
    std::fs::create_dir_all(other.join("deps")).unwrap();
    std::fs::write(&fake.gate, "").unwrap();
    assert_eq!(
        fake.maps.told(root, Some(MAP), false).state,
        State::Indexing
    );
    assert_eq!(
        fake.maps.told(&other, Some(MAP), false).state,
        State::Indexing
    );
    let runs = fake.runs_when(2);
    assert_ne!(
        runs[0].folder, runs[1].folder,
        "each in a folder of its own"
    );
    std::fs::remove_file(&fake.gate).unwrap();
    for (folder, note) in [(root, Some("deps is not installed")), (&*other, None)] {
        let told = fake.settled(folder);
        assert_eq!(told.state, State::Ready);
        assert_eq!(told.indexes[0].note.as_deref(), note);
        assert_eq!(told.map.unwrap().types["shop/Cart"].doc, "Holds the items.");
    }
    assert_eq!(fake.runs().len(), 2);
}

#[test]
fn a_newer_commits_index_stops_the_one_of_the_commit_before() {
    let fake = Fake::new();
    let (shop, first) = shop();
    let (root, repo) = (shop.root(), shop.repository());
    assert_eq!(fake.settled(root).state, State::Ready);

    std::fs::write(&fake.gate, "").unwrap();
    std::fs::write(repo.join("README.md"), "Second.\n").unwrap();
    commit(&repo, "second");
    let second = Fake::key_of(&repo, false);
    assert_eq!(
        fake.maps.told(root, Some(MAP), false).state,
        State::Indexing
    );
    let older = fake.runs_when(2)[1].pid;

    std::fs::write(repo.join("README.md"), "Third.\n").unwrap();
    let third = commit(&repo, "third");
    let told = fake.maps.told(root, Some(MAP), false);
    assert_eq!(told.state, State::Indexing);
    // Drawn from the last commit indexed meanwhile.
    assert_eq!(told.indexes[0].drawn.as_deref(), Some(first.as_str()));
    let newer = fake.runs_when(3)[2].pid;
    waits::until("the older indexer stops", || !alive(older));
    assert!(alive(newer));
    assert_eq!(fake.maps.jobs().running(), 1);

    std::fs::remove_file(&fake.gate).unwrap();
    let told = fake.settled(root);
    assert_eq!(told.state, State::Ready);
    assert_eq!(told.indexes[0].drawn.as_deref(), Some(third.as_str()));
    assert!(
        !fake.maps.0.cache.has(&second),
        "the stopped one is not kept"
    );
    assert_eq!(fake.maps.jobs().standing(&second), None, "nor kept failed");
    // The job lets go of its checkout once it kept the index.
    waits::until("the job ends", || fake.maps.jobs().running() == 0);
}

#[test]
fn a_job_that_breaks_off_is_kept_failed_and_made_again_when_asked() {
    let fake = Fake::new();
    let (shop, _) = shop();
    let (root, repo) = (shop.root(), shop.repository());
    let key = Fake::key_of(&repo, false);
    let slot = (repo.clone(), String::new(), "fake".to_owned());
    let (job, _) = fake.maps.jobs().start(slot.clone(), key.clone(), 0);
    // As its thread panicked, before it said how it ended.
    drop(Ending {
        maps: fake.maps.clone(),
        slot,
        key,
        job,
        ended: None,
    });
    let told = fake.maps.told(root, Some(MAP), false);
    let IndexState::Failed { reason } = &told.indexes[0].state else {
        panic!("not failed: {told:?}");
    };
    assert!(reason.contains("broke off"), "{reason}");
    assert_eq!(fake.maps.told(root, Some(MAP), true).state, State::Indexing);
    assert_eq!(fake.settled(root).state, State::Ready);
}

#[test]
fn an_index_that_cannot_be_read_as_the_map_is_drawn_leaves_it_incomplete() {
    use std::os::unix::fs::PermissionsExt as _;
    let fake = Fake::new();
    let (shop, _) = shop();
    let root = shop.root();
    assert_eq!(fake.settled(root).state, State::Ready);
    let file = std::fs::read_dir(fake.folder.join("cache/v1"))
        .unwrap()
        .flat_map(|commit| std::fs::read_dir(commit.unwrap().path()).unwrap())
        .map(|file| file.unwrap().path())
        .next()
        .unwrap();
    std::fs::set_permissions(&file, std::fs::Permissions::from_mode(0o000)).unwrap();
    // Another file of the repository, so that the map is drawn again.
    shop.write("notes.md", "");
    let told = fake.maps.told(root, Some(MAP), false);
    std::fs::set_permissions(&file, std::fs::Permissions::from_mode(0o644)).unwrap();
    assert_eq!(told.state, State::Incomplete);
    assert_eq!(told.indexes[0].drawn, None);
    assert!(matches!(told.indexes[0].state, IndexState::Failed { .. }));
    assert_eq!(told.map.unwrap().types.len(), 0);
    // Read now, as it is still kept.
    assert_eq!(fake.settled(root).state, State::Ready);
}

#[test]
fn the_code_checked_out_is_the_commit_and_the_folder_within_its_repository() {
    let root = TempDir::new();
    run_git(&root, &["init", "-q", "-b", "main"]).unwrap();
    let commit = commit(&root, "first");
    std::fs::create_dir_all(root.join("app/src")).unwrap();

    let top = index::Code::checked_out(&root).unwrap();
    let inner = index::Code::checked_out(&root.join("app/src")).unwrap();

    assert_eq!(
        (top.commit.as_str(), top.within.as_str()),
        (commit.as_str(), "")
    );
    assert_eq!(
        (inner.commit.as_str(), inner.within.as_str()),
        (commit.as_str(), "app/src/")
    );
    let empty = TempDir::new();
    run_git(&empty, &["init", "-q"]).unwrap();
    assert!(index::Code::checked_out(&empty).is_err(), "no commit yet");
}

#[test]
fn the_page_is_the_files_of_its_folder() {
    fn files(folder: &Path, under: &str, into: &mut Vec<String>) {
        for entry in std::fs::read_dir(folder).unwrap() {
            let entry = entry.unwrap();
            let name = format!("{under}{}", entry.file_name().into_string().unwrap());
            if entry.path().is_dir() {
                files(&entry.path(), &format!("{name}/"), into);
            } else {
                into.push(name);
            }
        }
    }
    let mut found = Vec::new();
    let folder = Path::new(env!("CARGO_MANIFEST_DIR")).join("../cox/plugins/map");
    files(&folder, "", &mut found);
    found.sort();
    let mut page: Vec<&str> = PAGE.iter().map(|(file, _)| *file).collect();
    page.sort_unstable();
    assert_eq!(found, page);
}

#[test]
fn what_changed_in_a_library_falls_on_it_and_once_on_each_box_around_each_that_holds_it() {
    let files = [
        "packages/kit/codes/ean.ts",
        "packages/kit/index.ts",
        "apps/core/src/slips/queue.ts",
    ]
    .map(str::to_owned);
    let bundle = crate::map::ael::tests::library::Kitted::new(true).bundle();
    let map = crate::map::ael::map::generated(&bundle, &files, &crate::map::ael::Shown::default());
    let lines = BTreeMap::from([(files[0].clone(), (3, 1)), (files[1].clone(), (1, 0))]);
    let changed = changed(&map, &lines);
    let on: Vec<&str> = changed.keys().map(String::as_str).collect();
    // The kit is in the core and in the printer driver, which link what
    // changed, and both are in the shop, which is told of it once.
    assert_eq!(on, ["core", "kit", "kit_codes", "printer_driver", "shop"]);
    let files = |id: &str| (changed[id].files, changed[id].added, changed[id].removed);
    assert_eq!(files("kit_codes"), (1, 3, 1));
    assert_eq!(files("kit"), (2, 4, 1));
    assert_eq!(files("core"), (2, 4, 1));
    assert_eq!(files("printer_driver"), (2, 4, 1));
    assert_eq!(files("shop"), (2, 4, 1));
}

#[test]
fn a_line_the_specification_says_anew_is_another_map_to_draw() {
    let bundle = |inspected: &str| {
        crate::map::ael::read::Bundle::of(inspected, r#"{ "diagnostics": [] }"#, None).unwrap()
    };
    let before = bundle(&inspected_with(|_, _| {}));
    let lines = crate::map::ael::structure::declared(&before);
    let ids = || before.components.keys().map(String::as_str);
    let apart = |from: &str, to: &str| {
        let siblings = before.components[from].parent == before.components[to].parent;
        from != to && siblings && !lines.contains(&(from, to))
    };
    let (from, to) = ids()
        .flat_map(|from| ids().map(move |to| (from, to)))
        .find(|(from, to)| apart(from, to))
        .unwrap();
    let after = bundle(&inspected_with(|id, found| {
        if id == from {
            let uses = &mut found["entity"]["body"]["Component"]["uses"];
            let target = serde_json::json!({ "target": { "kind": "component", "id": to } });
            match uses.as_array_mut() {
                Some(uses) => uses.push(target),
                None => *uses = serde_json::json!([target]),
            }
        }
    }));
    // The same map, as of a `uses` that goes by a boundary drawn already.
    let map = crate::map::ael::map::generated(&before, &[], &crate::map::ael::Shown::default());
    assert_ne!(
        declared_sum(&before, &map, &[]),
        declared_sum(&after, &map, &[])
    );
}
