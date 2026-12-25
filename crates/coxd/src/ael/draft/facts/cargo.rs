//! The Cargo crates of a repository: each `Cargo.toml` with a package,
//! its targets that can be started, and the crates it depends on.

use std::collections::BTreeMap;

use serde::Deserialize;

use super::{Ecosystem, Package, Program, ProgramKind, Tree, base, folder, join, key_of, known};

#[derive(Deserialize)]
struct Manifest {
    package: Option<Named>,
    lib: Option<toml::Value>,
    #[serde(default)]
    bin: Vec<Bin>,
    #[serde(default)]
    dependencies: BTreeMap<String, toml::Value>,
    #[serde(default, rename = "build-dependencies")]
    build_dependencies: BTreeMap<String, toml::Value>,
    /// What it depends on for some targets alone, by the target.
    #[serde(default)]
    target: BTreeMap<String, Target>,
}

#[derive(Deserialize)]
struct Target {
    #[serde(default)]
    dependencies: BTreeMap<String, toml::Value>,
    #[serde(default, rename = "build-dependencies")]
    build_dependencies: BTreeMap<String, toml::Value>,
}

#[derive(Deserialize)]
struct Named {
    name: String,
}

#[derive(Deserialize)]
struct Bin {
    name: String,
    path: Option<String>,
}

/// Adds the crates of `tree` to `packages`, by their folders, and what
/// each builds to start to `programs`.
pub(super) fn read(
    tree: &Tree<'_>,
    packages: &mut BTreeMap<String, Package>,
    programs: &mut Vec<Program>,
) {
    for file in tree.named("Cargo.toml") {
        let manifest = tree.text(file);
        let manifest = manifest.and_then(|text| toml::from_str::<Manifest>(&text).ok());
        let Some(manifest) = manifest else {
            continue;
        };
        let Some(package) = &manifest.package else {
            continue;
        };
        let dir = folder(file);
        let hints = known::hints(dir, &package.name);
        let some = manifest.target.values();
        let some = some.flat_map(|of| of.dependencies.iter().chain(&of.build_dependencies));
        let needs = (manifest.dependencies.iter()).chain(&manifest.build_dependencies);
        let needs = needs.chain(some).map(|(name, said)| {
            let renamed = said.get("package").and_then(toml::Value::as_str);
            renamed.unwrap_or(name).to_owned()
        });
        packages.insert(
            dir.to_owned(),
            Package {
                dir: dir.to_owned(),
                name: package.name.clone(),
                ecosystem: Ecosystem::Cargo,
                library: manifest.lib.is_some() || tree.has(&join(dir, "src/lib.rs")),
                depends_on: Vec::new(),
                files: 0,
                hints,
                called: vec![package.name.clone()],
                needs: needs.collect(),
            },
        );
        programs.extend(targets(tree, dir, &package.name, &manifest.bin));
    }
}

/// The programs the crate `name` in `dir` builds: its `src/main.rs`,
/// the files and folders of its `src/bin`, and what `bins` names beside
/// them.
fn targets(tree: &Tree<'_>, dir: &str, name: &str, bins: &[Bin]) -> Vec<Program> {
    let main = join(dir, "src/main.rs");
    let beside = join(dir, "src/bin");
    let mut entries: Vec<String> = Vec::new();
    if tree.has(&main) {
        entries.push(main.clone());
    }
    for file in tree.under(&beside) {
        let below = &file[beside.len() + 1..];
        let alone = !below.contains('/') && super::ends(below, "rs");
        if alone || below.ends_with("/main.rs") && below.matches('/').count() == 1 {
            entries.push(file.to_owned());
        }
    }
    for bin in bins {
        let entry = bin.path.as_ref().map(|path| join(dir, path));
        if let Some(entry) = entry.filter(|entry| tree.has(entry) && !entries.contains(entry)) {
            entries.push(entry);
        }
    }
    let program = |entry: String| {
        let said = bins.iter().find(|bin| {
            let path = bin.path.as_ref().map(|path| join(dir, path));
            path.as_ref() == Some(&entry)
        });
        let (key, named) = if entry == main {
            (key_of(dir), name)
        } else if base(&entry) == "main.rs" {
            (folder(&entry).to_owned(), base(folder(&entry)))
        } else {
            let stem = base(&entry).trim_end_matches(".rs");
            (entry.clone(), stem)
        };
        let name = said.map_or(named, |bin| bin.name.as_str()).to_owned();
        Program {
            hints: known::hints(&key, &name),
            key,
            package: dir.to_owned(),
            name,
            entry,
            kind: ProgramKind::Unknown,
            served: false,
            installed: false,
        }
    };
    entries.into_iter().map(program).collect()
}
