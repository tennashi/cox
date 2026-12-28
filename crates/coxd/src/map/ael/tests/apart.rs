//! The shop whose project keeps its specification in its own folder:
//! it is read, drawn and checked as the one a repository keeps is, and
//! nothing of it reaches the checkout.

use std::path::{Path, PathBuf};

use super::super::stand::Root;
use super::*;

#[test]
fn a_specification_the_project_keeps_is_read_with_nothing_written_in_the_checkout() {
    let shop = Shop::apart();
    let ael = shop.ael();
    assert_eq!(ael.spec(), shop.root().join("ael/shop"));
    assert_eq!(ael.code(), shop.repository());
    assert!(ael.is_backed());
    let first = untouched(&shop.repository(), || ael.read());
    assert_eq!(first.bundle.as_ref().unwrap(), &bundle());
    assert_eq!(shop.runs().len(), 3);
    // `ael` ran on a folder of the reading's own, which is gone.
    let roots = shop.roots();
    assert_eq!(roots.len(), 2);
    assert_eq!(roots[0], roots[1]);
    assert!(!roots[0].starts_with(shop.root()), "{roots:?}");
    assert!(!roots[0].exists(), "{roots:?}");
    // What `ael` generates is not kept with the specification.
    let mut left: Vec<String> = std::fs::read_dir(ael.spec().join(".ael"))
        .unwrap()
        .map(|entry| entry.unwrap().file_name().into_string().unwrap())
        .collect();
    left.sort();
    assert_eq!(left, [".gitignore", "cox", "ext", "kcl.mod", "system.k"]);

    assert_eq!(ael.read().stamp, first.stamp);
    shop.write("apps/core/src/entry.ts", "export const entry = 'core 2';\n");
    ael.read();
    assert_eq!(shop.runs().len(), 3);
    shop.specify(".ael/cox/order.k", "import ext.cox\n# Nothing more.\n");
    let again = untouched(&shop.repository(), || ael.read());
    assert_ne!(again.stamp, first.stamp);
    assert_eq!(shop.runs().len(), 6);
}

#[test]
fn a_repository_that_keeps_its_own_specification_is_read_where_it_is() {
    let shop = Shop::new();
    shop.ael().read().bundle.as_ref().unwrap();
    assert_eq!(shop.roots(), [shop.repository(), shop.repository()]);
    let ael = shop.ael();
    let root = Root::of(&ael).unwrap();
    assert_eq!(root.path(), shop.repository());
}

#[test]
fn the_folder_ael_reads_is_the_checkout_as_it_is_with_the_projects_specification_over_it() {
    let shop = Shop::apart();
    let repository = shop.repository();
    // A specification the repository has itself is not the one read.
    shop.write(".ael/kcl.mod", "[package]\nname = \"committed\"\n");
    shop.write(".ael/committed.k", "");
    shop.write(".cox/committed.k", "");
    shop.write(".gitignore", "ignored.ts\n");
    run_git(&repository, &["add", "-A"]).unwrap();
    run_git(&repository, &["commit", "-qm", "its own"]).unwrap();
    std::fs::remove_file(repository.join("apps/printer/src/driver.ts")).unwrap();
    std::os::unix::fs::symlink("core/src/entry.ts", repository.join("apps/entry.ts")).unwrap();
    shop.write("apps/core/src/new.ts", "export const added = 1;\n");
    shop.write("apps/core/src/ignored.ts", "");
    shop.specify(".ael/.gen/ael/generated.k", "");
    shop.specify(".git/HEAD", "ref: refs/heads/main\n");

    let ael = shop.ael();
    let at = untouched(&repository, || {
        let root = Root::of(&ael).unwrap();
        let at = root.path().to_owned();
        let has = |file: &str| at.join(file).symlink_metadata().is_ok();
        assert_eq!(
            std::fs::read_to_string(at.join(".ael/kcl.mod")).unwrap(),
            std::fs::read_to_string(ael.spec().join(".ael/kcl.mod")).unwrap()
        );
        assert!(has(".ael/system.k"));
        assert!(has("specs/quint/order/verify.qnt"));
        assert!(!has(".ael/committed.k"));
        assert!(!has(".cox"));
        assert!(!has(".ael/.gen"));
        assert!(!has(".git"));
        assert_eq!(
            std::fs::read_to_string(at.join("apps/core/src/entry.ts")).unwrap(),
            std::fs::read_to_string(repository.join("apps/core/src/entry.ts")).unwrap()
        );
        assert!(has("apps/core/src/new.ts"));
        assert!(!has("apps/core/src/ignored.ts"));
        assert!(!has("apps/printer/src/driver.ts"));
        assert_eq!(
            std::fs::read_link(at.join("apps/entry.ts")).unwrap(),
            Path::new("core/src/entry.ts")
        );
        at
    });
    assert!(!at.exists());
}

#[test]
fn a_checkout_git_does_not_list_is_the_reason_nothing_is_read() {
    let shop = Shop::apart();
    let ael = shop.ael();
    std::fs::remove_dir_all(shop.repository().join(".git")).unwrap();
    let read = ael.read();
    let why = read.bundle.as_ref().unwrap_err();
    assert!(
        why[0].contains("no folder for `ael` to read was made"),
        "{why:?}"
    );
    assert_eq!(shop.runs(), [] as [&str; 0]);
}

#[test]
fn the_map_of_a_specification_the_project_keeps_is_drawn_of_the_checkout_asked_for() {
    let shop = Shop::apart();
    let found = |rule: &str, file: &str| {
        json!({
            "severity": "error",
            "rule": rule,
            "message": "found",
            "loc": { "file": file, "line": 3 },
        })
    };
    let checked = json!({ "diagnostics": [
        found("bind/missing-verifier", ".ael/system.k"),
        found("bind/unowned-file", "apps/core/src/entry.ts"),
    ] });
    shop.answers("check.json", &checked.to_string());
    let worktree = shop.worktree("feature");
    std::fs::write(
        worktree.join("apps/core/src/orders/more.ts"),
        "export const more = 1;\n",
    )
    .unwrap();
    let names = |folder: &Path| -> Vec<String> {
        let maps = crate::map::list(folder).into_iter();
        maps.map(|named| named.name).collect()
    };
    for folder in [shop.root(), &shop.repository(), &worktree] {
        assert_eq!(names(folder), ["shop/ael"], "{}", folder.display());
    }
    let maps = shop.maps();
    let spec = shop.root().join("ael/shop/.ael");

    let told = untouched(&shop.repository(), || {
        maps.told(shop.root(), Some("shop/ael"), false)
    });
    assert_eq!(told.problems, [] as [&str; 0]);
    assert_eq!(told.file.as_ref(), Some(&spec));
    let map = told.map.as_ref().unwrap();
    assert_eq!(map.top.center, "shop");
    assert_eq!(
        map.files["directories/shop/apps/core/src/orders/rules.ts"],
        "orders"
    );
    assert!(
        !map.files
            .contains_key("directories/shop/apps/core/src/orders/more.ts")
    );
    // What the check found in the specification is where the project
    // keeps it, and what it found in the code where the code is.
    let sites: Vec<&str> = (map.drift.iter())
        .flat_map(|drift| drift.at.iter().map(|site| site.file.as_str()))
        .collect();
    assert_eq!(
        sites,
        [
            "ael/shop/.ael/system.k",
            "directories/shop/apps/core/src/entry.ts"
        ]
    );

    // A chat in the checkout, and one in a worktree, name it without
    // the repository, and are told of their own code.
    let near = untouched(&shop.repository(), || {
        maps.told(&shop.repository(), Some("ael"), false)
    });
    assert_eq!(near.file.as_ref(), Some(&spec));
    assert_eq!(near.map.as_ref().unwrap().files, map.files);
    let there = untouched(&worktree, || maps.told(&worktree, Some("ael"), false));
    assert_eq!(there.file.as_ref(), Some(&spec));
    let files = &there.map.as_ref().unwrap().files;
    assert_eq!(
        files["worktrees/shop/feature/apps/core/src/orders/more.ts"],
        "orders"
    );
    assert_eq!(shop.roots().len(), 4, "{:?}", shop.runs());
}

#[test]
fn a_path_ael_tells_is_shown_where_its_file_is() {
    let shop = Shop::apart();
    let shown = shop.ael().shown(shop.root()).unwrap();
    assert_eq!(shown.code(), "directories/shop/");
    for (told, at) in [
        (".ael", "ael/shop/.ael"),
        (".ael/system.k", "ael/shop/.ael/system.k"),
        (".cox/order.k", "ael/shop/.cox/order.k"),
        (".aelish/notes.md", "directories/shop/.aelish/notes.md"),
        (
            "apps/core/src/entry.ts",
            "directories/shop/apps/core/src/entry.ts",
        ),
    ] {
        assert_eq!(shown.file(told), at);
    }
    assert_eq!(shop.ael().shown(&shop.repository()), None);
}

#[test]
#[should_panic(expected = "is not as it was")]
fn a_file_written_in_a_checkout_is_seen() {
    let shop = Shop::apart();
    untouched(&shop.repository(), || shop.write("apps/new.ts", ""));
}

#[test]
fn a_contract_the_project_keeps_is_told_with_its_files_in_the_projects_folder() {
    let shop = Shop::apart();
    let worktree = shop.worktree("feature");
    let kept = shop.root().join("ael/shop/specs/quint/order");
    for (folder, checkout) in [
        (shop.root().to_owned(), shop.repository()),
        (shop.repository(), shop.repository()),
        (worktree.clone(), worktree),
    ] {
        let told = untouched(&checkout, || {
            crate::contracts::contract::told(&folder, "shop/order", None)
        });
        let crate::contracts::contract::Told::Drawn { file, contract, .. } = &told else {
            panic!("{told:?}");
        };
        assert_eq!(file, "ael/shop/.ael");
        let drawn = serde_json::to_value(contract).unwrap();
        assert_eq!(drawn["model"]["files"][0]["name"], "verify.qnt");

        let project = crate::contracts::named::Project::of(&folder);
        assert_eq!(crate::contracts::contract::names(&project), ["shop/order"]);
        let of_model =
            crate::contracts::contract::of_model(&project, "order", Some("shop")).unwrap();
        assert_eq!(of_model.home.folder(), kept);
        assert_eq!(of_model.home.model(), kept.join("model"));
        assert_eq!(of_model.home.local(), ".ael");
        let bound = crate::contracts::contract::bound(&project, "shop/order", None).unwrap();
        assert_eq!(bound.file, "ael/shop/.ael");
        assert_eq!(
            bound.evidence_file,
            "ael/shop/specs/quint/order/evidence.json"
        );
        let shelves = crate::contracts::shelf::Shelf::of(&project.places[1]);
        let runs = shelves
            .iter()
            .find(|shelf| shelf.holds == crate::contracts::shelf::Holds::Runs("order".to_owned()));
        assert_eq!(runs.unwrap().folder(), kept.join("runs"));
    }
}

#[test]
fn a_project_that_keeps_its_ael_elsewhere_from_now_on_is_told_anew_and_no_file_moves() {
    let shop = Shop::apart();
    let root = shop.root();
    let files = |folder: &Path| {
        let mut files = Vec::new();
        let mut folders = vec![folder.to_owned()];
        while let Some(folder) = folders.pop() {
            for entry in std::fs::read_dir(&folder).unwrap() {
                let entry = entry.unwrap();
                if entry.file_name() == ".git" {
                    continue;
                }
                let stat = entry.metadata().unwrap();
                if stat.is_dir() {
                    folders.push(entry.path());
                } else {
                    files.push((entry.path(), stat.len(), stat.modified().unwrap()));
                }
            }
        }
        files.sort();
        files
    };
    // The repository has a specification of its own too, another one.
    copy(&root.join("ael/shop"), &shop.repository());
    let own = std::fs::read_to_string(shop.repository().join(".ael/system.k")).unwrap();
    shop.write(".ael/system.k", &format!("{own}\n# The repository's.\n"));
    let before = (files(&root.join("ael")), files(&shop.repository()));
    let tag = |folder: &Path| {
        let told = crate::contracts::contract::told(folder, "shop/order", None);
        let crate::contracts::contract::Told::Drawn { file, tag, .. } = told else {
            panic!("{told:?}");
        };
        (file, tag)
    };
    let (kept_file, kept_tag) = tag(root);
    assert_eq!(kept_file, "ael/shop/.ael");
    let kept_stamp = shop.ael().read().stamp.clone();

    Placement::Repository.keep(root).unwrap();
    let (own_file, own_tag) = tag(root);
    assert_eq!(own_file, "directories/shop/.ael");
    assert_ne!(own_tag, kept_tag);
    assert_eq!(shop.ael().code(), shop.ael().spec());
    assert_ne!(shop.ael().read().stamp, kept_stamp);
    assert_eq!(shop.roots().last(), Some(&shop.repository()));

    Placement::Project.keep(root).unwrap();
    assert_eq!(tag(root), (kept_file, kept_tag));
    // But what `ael` generates where it is run, nothing changed.
    let after = (files(&root.join("ael")), files(&shop.repository()));
    let generated = |(file, ..): &(PathBuf, u64, std::time::SystemTime)| {
        file.starts_with(shop.repository().join(".ael/.gen"))
    };
    assert_eq!(after.0, before.0);
    let own: Vec<_> = (after.1.into_iter())
        .filter(|file| !generated(file))
        .collect();
    assert_eq!(own, before.1);
}

/// The real `ael` and `kcl`, named in `COX_AEL_BIN` and `COX_KCL_BIN`,
/// with what `kcl` fetches kept in the shop's folder.
fn real_programs(shop: &Shop) -> Tools {
    let named = |variable: &str| PathBuf::from(std::env::var_os(variable).unwrap());
    Tools {
        ael: named("COX_AEL_BIN"),
        kcl: Some(named("COX_KCL_BIN")),
        kcl_home: Some(shop.root().join("kcl-home")),
    }
}

fn rules(bundle: &Bundle) -> Vec<&str> {
    let rules = bundle.diagnostics.iter();
    rules.map(|found| found.rule.as_str()).collect()
}

/// Reads the shop whose project keeps its specification with the real
/// `ael` and `kcl`, which see no Git repository of the specification
/// and still check it against the code: run it when either is given a
/// new version.
#[test]
#[ignore = "runs the real ael and kcl"]
fn the_real_programs_read_a_specification_the_project_keeps() {
    let shop = Shop::apart();
    let tools = real_programs(&shop);
    let (ael, repository) = (shop.ael(), shop.repository());
    let read = || untouched(&repository, || read::run::read_with(&ael, &tools).unwrap());

    let first = read();
    assert_eq!(first, bundle());
    assert!(!rules(&first).contains(&"spec/readonly"), "{first:?}");

    // The code is checked as it is in the checkout now, committed or not.
    shop.write("tools/label.ts", "export const label = 'tea';\n");
    let unowned = read();
    let of_the_file = |found: &read::Diagnostic| {
        found.rule == "bind/unowned-file" && found.message.contains("tools/label.ts")
    };
    assert!(
        unowned.diagnostics.iter().any(of_the_file),
        "{:?}",
        unowned.diagnostics
    );

    std::fs::remove_file(ael.spec().join("specs/quint/order/verify.qnt")).unwrap();
    let unverified = read();
    assert!(
        rules(&unverified).contains(&"bind/missing-verifier"),
        "{:?}",
        unverified.diagnostics
    );
    assert!(!rules(&unverified).contains(&"spec/readonly"));
}

/// Reads what Cox inserts from a `.cox/` the project keeps, a package
/// that depends on Cox's own, fetched from a tag of a Git repository
/// made here: run it when the package or either program changes.
#[test]
#[ignore = "runs the real ael and kcl"]
fn the_real_programs_read_the_package_a_project_keeps() {
    let shop = Shop::apart();
    let (ael, repository) = (shop.ael(), shop.repository());
    let spec = ael.spec().to_owned();
    let testdata = Path::new(env!("CARGO_MANIFEST_DIR")).join("src/map/ael/testdata");
    copy(&testdata.join("cox"), &spec.join(".cox"));
    std::fs::remove_dir_all(spec.join(".ael/ext")).unwrap();
    std::fs::remove_dir_all(spec.join(".ael/cox")).unwrap();
    let upstream = shop.root().join("upstream");
    let package = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../kcl/cox");
    copy(&package, &upstream.join("kcl/cox"));
    run_git(&upstream, &["init", "-q"]).unwrap();
    run_git(&upstream, &["add", "-A"]).unwrap();
    run_git(&upstream, &["commit", "-qm", "the package"]).unwrap();
    run_git(&upstream, &["tag", "-am", "0.3.0", "kcl-cox-v0.3.0"]).unwrap();
    let module = std::fs::read_to_string(spec.join(".cox/kcl.mod")).unwrap();
    let from = format!("file://{}", upstream.display());
    shop.specify(
        ".cox/kcl.mod",
        &module.replace("https://github.com/tennashi/cox", &from),
    );
    std::fs::remove_file(spec.join(".cox/kcl.mod.lock")).unwrap();
    let tools = real_programs(&shop);

    let read = untouched(&repository, || read::run::read_with(&ael, &tools).unwrap());
    assert_eq!(read, bundle());
    // `kcl` wrote its lock where it ran, which is gone with the folder.
    assert!(!spec.join(".cox/kcl.mod.lock").exists());
}
