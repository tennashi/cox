//! The `package.json` packages of a repository: what each starts, as a
//! server, a browser app or a command, and the packages it depends on.

use std::collections::BTreeMap;

use serde_json::Value;

use super::{Ecosystem, Package, Program, ProgramKind, Tree, base, folder, join, key_of, known};

/// The build tools whose name in a script says a browser app.
const BUNDLERS: [&str; 10] = [
    "vite",
    "next",
    "react-scripts",
    "webpack",
    "astro",
    "nuxt",
    "parcel",
    "remix",
    "ng",
    "svelte-kit",
];

/// What starts a script's file, and is no file itself.
const RUNNERS: [&str; 8] = [
    "bun", "node", "tsx", "ts-node", "deno", "run", "npx", "bunx",
];

/// Adds the packages of `tree` to `packages`, by their folders, and
/// what each starts to `programs`. A folder that is a crate or a Go
/// module already stays that, and takes the package's name and what it
/// depends on.
pub(super) fn read(
    tree: &Tree<'_>,
    packages: &mut BTreeMap<String, Package>,
    programs: &mut Vec<Program>,
) {
    for file in tree.named("package.json") {
        if file.split('/').any(|part| part == "node_modules") {
            continue;
        }
        let manifest = tree.text(file);
        let manifest = manifest.and_then(|text| serde_json::from_str::<Value>(&text).ok());
        let Some(manifest) = manifest else {
            continue;
        };
        let dir = folder(file);
        let name = manifest["name"].as_str().unwrap_or_default();
        let needs = ["dependencies", "devDependencies", "peerDependencies"];
        let needs = needs.iter().filter_map(|of| manifest[*of].as_object());
        let needs: Vec<String> = needs.flat_map(|of| of.keys().cloned()).collect();
        if let Some(package) = packages.get_mut(dir) {
            package.called.push(name.to_owned());
            package.needs.extend(needs);
            continue;
        }
        let mut started = started(tree, dir, name, &manifest);
        let imported = ["main", "module", "exports", "types"];
        let imported = imported.iter().any(|field| !manifest[*field].is_null());
        // The manifest at the root of a workspace is a package of its
        // own only where it starts something of its own, and not what
        // a package of the workspace holds; one that only holds the
        // tools of the repository is none.
        let workspace = !manifest["workspaces"].is_null();
        if dir.is_empty() && workspace {
            started.retain(|program| {
                let mut above = folder(&program.entry);
                let mut held = false;
                while !above.is_empty() {
                    held |= tree.has(&join(above, "package.json"));
                    above = folder(above);
                }
                !held
            });
        }
        if dir.is_empty() && started.is_empty() && (workspace || !imported) {
            continue;
        }
        let short = name.rsplit('/').next().unwrap_or(name);
        packages.insert(
            dir.to_owned(),
            Package {
                dir: dir.to_owned(),
                name: name.to_owned(),
                ecosystem: Ecosystem::Node,
                library: imported,
                depends_on: Vec::new(),
                files: 0,
                hints: known::hints(dir, short),
                called: vec![name.to_owned()],
                needs,
            },
        );
        programs.extend(started);
    }
}

/// What the package `name` in `dir` starts, as `manifest` says: its
/// commands, the server its `start` script runs, or the browser app its
/// scripts build.
fn started(tree: &Tree<'_>, dir: &str, name: &str, manifest: &Value) -> Vec<Program> {
    let short = name.rsplit('/').next().unwrap_or(name);
    let named = if dir.is_empty() { short } else { base(dir) };
    let program = |key: String, name: &str, entry: String, kind: ProgramKind| Program {
        hints: known::hints(&key, name),
        key,
        package: dir.to_owned(),
        name: name.to_owned(),
        entry,
        kind,
        served: false,
        installed: false,
    };
    let script = |of: &str| manifest["scripts"][of].as_str().unwrap_or_default();
    match &manifest["bin"] {
        Value::String(entry) => {
            return vec![program(
                key_of(dir),
                named,
                join(dir, entry),
                ProgramKind::Cli,
            )];
        }
        Value::Object(commands) if !commands.is_empty() => {
            let alone = commands.len() == 1;
            let commands = commands.iter().filter_map(|(command, entry)| {
                let entry = join(dir, entry.as_str()?);
                let key = if alone { key_of(dir) } else { entry.clone() };
                Some(program(key, command, entry, ProgramKind::Cli))
            });
            return commands.collect();
        }
        _ => {}
    }
    let words = |script: &str| -> Vec<String> {
        let words = script.split(|c: char| c.is_whitespace() || c == '&' || c == ';');
        words.map(str::to_owned).collect()
    };
    let entry = words(script("start")).into_iter().find(|word| {
        !RUNNERS.contains(&word.as_str()) && known::is_source(word) && tree.has(&join(dir, word))
    });
    if let Some(entry) = entry {
        let entry = join(dir, &entry);
        return vec![program(key_of(dir), named, entry, ProgramKind::Server)];
    }
    let bundled = ["build", "dev", "start"].iter().any(|of| {
        let words = words(script(of));
        words.iter().any(|word| BUNDLERS.contains(&word.as_str()))
    });
    if bundled {
        let page = join(dir, "index.html");
        let entry = if tree.has(&page) {
            page
        } else {
            join(dir, "package.json")
        };
        return vec![program(key_of(dir), named, entry, ProgramKind::BrowserApp)];
    }
    Vec::new()
}
