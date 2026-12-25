//! The Go modules of a repository: each `go.mod`, the folders of it
//! whose package is `main`, and the modules it requires.

use std::collections::{BTreeMap, BTreeSet};

use super::{Ecosystem, Package, Program, ProgramKind, Tree, base, folder, key_of, known, within};

/// Adds the modules of `tree` to `packages`, by their folders, and the
/// commands of each to `programs`.
pub(super) fn read(
    tree: &Tree<'_>,
    packages: &mut BTreeMap<String, Package>,
    programs: &mut Vec<Program>,
) {
    let modules: Vec<&str> = tree.named("go.mod").map(folder).collect();
    for dir in &modules {
        let Some(manifest) = tree.text(&super::join(dir, "go.mod")) else {
            continue;
        };
        let Some(path) = module(&manifest) else {
            continue;
        };
        let last = path.rsplit('/').next().unwrap_or(&path);
        let name = if dir.is_empty() { last } else { base(dir) };
        // A folder of a module inside this one is that module's.
        let own = |file: &&str| {
            let deeper = |other: &&str| other.len() > dir.len() && within(other, file);
            super::ends(file, "go") && known::is_source(file) && !modules.iter().any(deeper)
        };
        let mut commands: BTreeSet<&str> = BTreeSet::new();
        let mut imported = false;
        for file in tree.under(dir).filter(own) {
            let text = tree.text(file).unwrap_or_default();
            if ignored(&text) {
                continue;
            }
            if is_main(&text) {
                commands.insert(folder(file));
            } else {
                imported = true;
            }
        }
        packages.insert(
            (*dir).to_owned(),
            Package {
                dir: (*dir).to_owned(),
                name: name.to_owned(),
                ecosystem: Ecosystem::Go,
                library: imported,
                depends_on: Vec::new(),
                files: 0,
                hints: known::hints(dir, name),
                called: vec![path.clone()],
                needs: required(&manifest),
            },
        );
        for command in commands {
            let name = if command == *dir { name } else { base(command) };
            programs.push(Program {
                key: key_of(command),
                package: (*dir).to_owned(),
                name: name.to_owned(),
                entry: main_of(tree, command),
                kind: ProgramKind::Unknown,
                hints: known::hints(command, name),
                served: false,
                installed: false,
            });
        }
    }
}

/// The path of the module `manifest`, the text of a `go.mod`, says.
fn module(manifest: &str) -> Option<String> {
    let said = manifest.lines().find_map(|line| {
        let path = line.trim().strip_prefix("module ")?;
        Some(path.trim().trim_matches('"').to_owned())
    });
    said.filter(|path| !path.is_empty())
}

/// The modules `manifest` requires, by their paths.
fn required(manifest: &str) -> Vec<String> {
    let mut required = Vec::new();
    let mut listing = false;
    for line in manifest.lines().map(str::trim) {
        if line == "require (" {
            listing = true;
        } else if line == ")" {
            listing = false;
        } else if let Some(one) = line.strip_prefix("require ") {
            required.extend(one.split_whitespace().next().map(str::to_owned));
        } else if listing {
            required.extend(line.split_whitespace().next().map(str::to_owned));
        }
    }
    required
}

/// Whether the Go file `text` is left out of every build: a constraint
/// before its package clause says `ignore`, as a file run by hand with
/// `go run` to generate code does.
fn ignored(text: &str) -> bool {
    let lines = text.lines().map(str::trim);
    let mut before = lines.take_while(|line| !line.starts_with("package "));
    before.any(|line| {
        let said = line.strip_prefix("//go:build ");
        let said = said.or_else(|| line.strip_prefix("// +build "));
        said.is_some_and(|said| said.split_whitespace().any(|word| word == "ignore"))
    })
}

/// Whether the Go file `text` is of the package `main`.
fn is_main(text: &str) -> bool {
    let clause = text.lines().map(str::trim);
    let mut clause = clause.filter(|line| line.starts_with("package "));
    clause.next() == Some("package main")
}

/// The file the command in `dir` starts at: its `main.go`, or its first
/// file.
fn main_of(tree: &Tree<'_>, dir: &str) -> String {
    let main = super::join(dir, "main.go");
    if tree.has(&main) {
        return main;
    }
    let files = tree.under(dir);
    let mut files = files.filter(|file| {
        let built = tree.text(file).is_some_and(|text| !ignored(&text));
        folder(file) == dir && known::is_source(file) && built
    });
    files.next().map_or(main, str::to_owned)
}
