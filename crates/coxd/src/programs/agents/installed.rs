//! Finding the programs of an agent of the registry where the human
//! installed them, on a `PATH`, so that Cox runs one of those, the first
//! unless the human chose another (see [`crate::programs::binaries`]), not one it
//! fetches. What counts as the agent's program goes by how the registry
//! has Cox come by it:
//!
//! - A package `npx` runs: a link on the `PATH` into the package's folder,
//!   `node_modules/<package>`, which is how `npm install -g` and
//!   Homebrew's formulae of npm packages lay one out. Of several such
//!   links into one folder, the one `npx` would run, as the package's
//!   `package.json` says.
//! - A package `uvx` runs: a program named as the package, which is what
//!   `uvx` runs of it.
//! - A program Cox downloads: a program named as the archive's.
//!
//! The program is not asked its version: the one the human installed is
//! the one they keep.

use std::collections::HashMap;
use std::ffi::OsStr;
use std::path::{Path, PathBuf};

use serde::Deserialize;

use super::{Known, Program, check, is_assignment, package_at, without_version};

/// The program of an agent of the registry, found installed.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct Found {
    /// What runs it as the registry runs the agent: what the registry
    /// sets of the environment, the program, then the registry's
    /// arguments.
    pub command: Vec<String>,
    /// Where the program is.
    pub path: PathBuf,
}

impl AsRef<Path> for Found {
    fn as_ref(&self) -> &Path {
        &self.path
    }
}

/// The programs of `listed`, agents as the registry lists them, found on
/// `path`, a `PATH`, in its order, each file once, by their agent's id.
/// None with no `path`.
pub(super) fn installed(listed: &[Known], path: &OsStr) -> HashMap<String, Vec<Found>> {
    // A folder that is not absolute would be read from wherever Cox runs.
    // `npx` puts the folder of what it fetched, in its cache, `_npx`, on
    // the `PATH` of what it starts, Cox among them: that is not what the
    // human installed, as a `node_modules/.bin` of mise's is.
    let folders: Vec<PathBuf> = std::env::split_paths(path)
        .filter(|folder| folder.is_absolute() && !folder.iter().any(|part| part == "_npx"))
        .collect();
    if folders.is_empty() {
        return HashMap::new();
    }
    let named = |name: &OsStr| crate::programs::binaries::in_folders(name, &folders);
    let mut links = None;
    listed
        .iter()
        .filter_map(|known| {
            let command = &known.command;
            let program = command.iter().position(|arg| !is_assignment(arg))?;
            let (paths, args) = match (&known.program, package_at(command)) {
                (Program::Downloaded(_), _) => {
                    (named(Path::new(&command[program]).file_name()?), program)
                }
                (Program::Named, Some(package)) => {
                    let name = without_version(&command[package]);
                    let runner = Path::new(&command[program]).file_name()?;
                    let paths = if runner == "uvx" {
                        named(OsStr::new(name))
                    } else {
                        linked(links.get_or_insert_with(|| self::links(&folders)), name)
                    };
                    (paths, package)
                }
                _ => return None,
            };
            let found: Vec<Found> = paths
                .into_iter()
                .map(|path| Found {
                    command: command[..program]
                        .iter()
                        .cloned()
                        .chain([path.to_string_lossy().into_owned()])
                        .chain(command[args + 1..].iter().cloned())
                        .collect(),
                    path,
                })
                .collect();
            (!found.is_empty()).then(|| (known.id.clone(), found))
        })
        .collect()
}

/// A link on the `PATH` to a program.
struct Link {
    link: PathBuf,
    /// The program, past every link on the way to it.
    to: PathBuf,
}

/// The links to programs in `folders`, in the order a shell looks through
/// them, those of a folder by their names.
fn links(folders: &[PathBuf]) -> Vec<Link> {
    folders
        .iter()
        .flat_map(|folder| {
            let mut links: Vec<PathBuf> = std::fs::read_dir(folder)
                .into_iter()
                .flatten()
                .flatten()
                .filter(|entry| entry.file_type().is_ok_and(|kind| kind.is_symlink()))
                .map(|entry| entry.path())
                .collect();
            links.sort();
            links
        })
        .filter_map(|link| {
            let to = link.canonicalize().ok()?;
            check::runs(&to).then_some(Link { link, to })
        })
        .collect()
}

/// The links of `links` that run `package`, an npm package by its name:
/// of each folder of the package that any leads into, in the order they
/// lead there, the one `npx` would run.
fn linked(links: &[Link], package: &str) -> Vec<PathBuf> {
    let mut folders: Vec<(PathBuf, Vec<&Path>)> = Vec::new();
    for link in links {
        let Some(folder) = package_folder(&link.to, package) else {
            continue;
        };
        match folders.iter_mut().find(|(other, _)| *other == folder) {
            Some((_, links)) => links.push(&link.link),
            None => folders.push((folder, vec![&link.link])),
        }
    }
    folders
        .into_iter()
        .filter_map(|(folder, links)| {
            let chosen = match bins(&folder) {
                Some(bins) => {
                    let name = bin(&bins, package)?;
                    links
                        .into_iter()
                        .find(|link| link.file_name() == Some(OsStr::new(&name)))
                }
                None if links.len() == 1 => links.into_iter().next(),
                None => None,
            };
            chosen.map(Path::to_owned)
        })
        .collect()
}

/// The folder of `package` that `file` is in, as
/// `.../node_modules/@scope/name`.
fn package_folder(file: &Path, package: &str) -> Option<PathBuf> {
    let folder: Vec<&OsStr> = std::iter::once("node_modules")
        .chain(package.split('/'))
        .map(OsStr::new)
        .collect();
    let parts: Vec<&OsStr> = file.iter().collect();
    let end = parts
        .windows(folder.len())
        .position(|window| window == folder)?
        + folder.len();
    (end < parts.len()).then(|| parts[..end].iter().collect())
}

/// A package's `package.json`, of which only what it runs is read.
#[derive(Deserialize)]
struct Manifest {
    #[serde(default)]
    bin: serde_json::Value,
}

/// What the package in `folder` says it runs, the `bin` of its
/// `package.json`, or `None` when that cannot be read.
fn bins(folder: &Path) -> Option<serde_json::Value> {
    let text = std::fs::read_to_string(folder.join("package.json")).ok()?;
    let manifest: Manifest = serde_json::from_str(&text).ok()?;
    Some(manifest.bin)
}

/// The name of the program `npx` runs of `package`, whose `package.json`
/// has `bins` as its `bin`: its only one, or of several, the one named as
/// the package without its scope.
fn bin(bins: &serde_json::Value, package: &str) -> Option<String> {
    let name = package.rsplit('/').next().unwrap_or(package);
    match bins {
        serde_json::Value::String(_) => Some(name.to_owned()),
        serde_json::Value::Object(bins) if bins.len() == 1 => bins.keys().next().cloned(),
        serde_json::Value::Object(bins) => bins.contains_key(name).then(|| name.to_owned()),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use std::ffi::OsString;
    use std::os::unix::fs::{PermissionsExt as _, symlink};

    use super::super::{Agents, registry_for};
    use super::*;
    use crate::programs::binaries::{self, Choice, Kind, Managed, Runs};
    use crate::testing::TempDir;

    const REGISTRY_JSON: &str = r#"{"agents": [
        {"id": "gemini", "name": "Gemini CLI", "version": "0.66.0",
         "distribution": {"npx": {"package": "@google/gemini-cli@0.66.0", "args": ["--acp"],
                                  "env": {"GEMINI_MODE": "acp"}}}},
        {"id": "fast-agent", "name": "fast-agent", "version": "0.10.1",
         "distribution": {"uvx": {"package": "fast-agent-acp==0.10.1", "args": ["-x"]}}},
        {"id": "opencode", "name": "OpenCode", "version": "1.2.3",
         "distribution": {"binary": {"here": {
            "archive": "https://example.com/opencode.zip", "sha256": "ab12",
            "cmd": "./dist/opencode", "args": ["acp"], "env": {"OPENCODE_MODE": "acp"}}}}}
    ]}"#;

    const GEMINI: &str = "registry:gemini";
    const NPX_GEMINI: &str = "GEMINI_MODE=acp npx -y @google/gemini-cli@0.66.0 --acp";

    fn args(command: &str) -> Vec<String> {
        command.split(' ').map(str::to_owned).collect()
    }

    /// The agents of [`REGISTRY_JSON`], with `own` as the human's, looking
    /// on `path`.
    fn agents(own: Vec<Known>, path: &[&Path]) -> Agents {
        let listed = registry_for(REGISTRY_JSON, "here").unwrap();
        Agents::new(Vec::new(), own, listed).on_path(std::env::join_paths(path).unwrap())
    }

    fn own(name: &str, command: &str) -> Known {
        Known {
            id: name.to_owned(),
            name: name.to_owned(),
            command: args(command),
            listed: false,
            program: Program::Named,
        }
    }

    /// Writes a program at `file`, making the folders it is in.
    fn program(file: &Path) {
        std::fs::create_dir_all(file.parent().unwrap()).unwrap();
        std::fs::write(file, "#!/bin/sh\n").unwrap();
        std::fs::set_permissions(file, std::fs::Permissions::from_mode(0o755)).unwrap();
    }

    /// Installs `@google/gemini-cli` under `prefix` as `npm install -g`
    /// does, with `manifest` as its `package.json`, if given, and a link
    /// in `bin` for each of `bins`, and answers `bin`.
    fn npm(prefix: &Path, manifest: Option<&str>, bins: &[&str]) -> PathBuf {
        let package = prefix.join("lib/node_modules/@google/gemini-cli");
        let bin = prefix.join("bin");
        std::fs::create_dir_all(&bin).unwrap();
        for name in bins {
            let file = package.join(format!("dist/{name}.js"));
            program(&file);
            symlink(&file, bin.join(name)).unwrap();
        }
        if let Some(manifest) = manifest {
            std::fs::write(package.join("package.json"), manifest).unwrap();
        }
        bin
    }

    #[test]
    fn a_package_npm_installed_runs_from_its_link_on_the_path() {
        let prefix = TempDir::new();
        let bin = npm(
            &prefix,
            Some(r#"{"bin": {"gemini": "dist/gemini.js"}}"#),
            &["gemini"],
        );
        let gemini = agents(Vec::new(), &[&bin]).of(Some(GEMINI));
        let link = bin.join("gemini");
        assert_eq!(
            gemini.command,
            ["GEMINI_MODE=acp", link.to_str().unwrap(), "--acp"]
        );
        assert_eq!(gemini.program, Program::Installed(link));
        assert_eq!(gemini.name, "Gemini CLI");
        assert!(gemini.listed);
    }

    #[test]
    fn a_package_homebrew_installed_runs_from_its_link_through_the_cellar() {
        let prefix = TempDir::new();
        let cellar = prefix.join("Cellar/gemini-cli/0.66.0");
        let inner = npm(
            &cellar.join("libexec"),
            Some(r#"{"bin": "dist/gemini.js"}"#),
            &["gemini-cli"],
        );
        std::fs::create_dir_all(cellar.join("bin")).unwrap();
        symlink(inner.join("gemini-cli"), cellar.join("bin/gemini-cli")).unwrap();
        let bin = prefix.join("bin");
        std::fs::create_dir(&bin).unwrap();
        symlink(
            "../Cellar/gemini-cli/0.66.0/bin/gemini-cli",
            bin.join("gemini-cli"),
        )
        .unwrap();
        let gemini = agents(Vec::new(), &[&bin]).of(Some(GEMINI));
        assert_eq!(gemini.program, Program::Installed(bin.join("gemini-cli")));
    }

    #[test]
    fn a_program_that_is_not_of_the_package_is_not_taken_for_it() {
        let folder = TempDir::new();
        let bin = folder.join("bin");
        // A program of the name, and a link of the name to another program.
        program(&bin.join("gemini"));
        let other = folder.join("other");
        program(&other.join("lib/node_modules/gemini-cli/dist/gemini.js"));
        program(&other.join("bin/target"));
        symlink(other.join("bin/target"), other.join("bin/gemini")).unwrap();
        symlink(
            other.join("lib/node_modules/gemini-cli/dist/gemini.js"),
            other.join("bin/gemini-cli"),
        )
        .unwrap();
        let gemini = agents(Vec::new(), &[&bin, &other.join("bin")]).of(Some(GEMINI));
        assert_eq!(gemini.command, args(NPX_GEMINI));
        assert_eq!(gemini.program, Program::Named);
    }

    #[test]
    fn what_npx_fetched_for_the_run_cox_is_part_of_is_not_taken_as_installed() {
        let cache = TempDir::new();
        let fetched = cache.join("_npx/d820eb7d96bc2600");
        let package = fetched.join("node_modules/@google/gemini-cli/dist/gemini.js");
        program(&package);
        let bin = fetched.join("node_modules/.bin");
        std::fs::create_dir(&bin).unwrap();
        symlink(&package, bin.join("gemini")).unwrap();
        let gemini = agents(Vec::new(), &[&bin]).of(Some(GEMINI));
        assert_eq!(gemini.command, args(NPX_GEMINI));

        // A `node_modules/.bin` elsewhere is installed, as mise installs a
        // package.
        let mise = TempDir::new();
        let latest = mise.join("installs/npm-google-gemini-cli/latest/node_modules");
        program(&latest.join("@google/gemini-cli/dist/gemini.js"));
        let bin = latest.join(".bin");
        std::fs::create_dir(&bin).unwrap();
        symlink("../@google/gemini-cli/dist/gemini.js", bin.join("gemini")).unwrap();
        let gemini = agents(Vec::new(), &[&bin]).of(Some(GEMINI));
        assert_eq!(gemini.program, Program::Installed(bin.join("gemini")));
    }

    #[test]
    fn of_several_programs_of_a_package_the_one_npx_would_run_is_taken() {
        let installed = |manifest: Option<&str>, bins: &[&str]| {
            let prefix = TempDir::new();
            let bin = npm(&prefix, manifest, bins);
            match agents(Vec::new(), &[&bin]).of(Some(GEMINI)).program {
                Program::Installed(path) => {
                    Some(path.file_name().unwrap().to_str().unwrap().to_owned())
                }
                _ => None,
            }
        };
        let several = r#"{"bin": {"gemini": "a.js", "gemini-cli": "b.js"}}"#;
        assert_eq!(
            installed(Some(several), &["gemini", "gemini-cli"]).as_deref(),
            Some("gemini-cli")
        );
        // None is named as the package: `npx` would not know which to run.
        let unnamed = r#"{"bin": {"gemini": "a.js", "gem": "b.js"}}"#;
        assert_eq!(installed(Some(unnamed), &["gemini", "gem"]), None);
        assert_eq!(installed(Some("{}"), &["gemini"]), None);
        // With no `package.json` to say, only a lone program is taken.
        assert_eq!(installed(None, &["gemini"]).as_deref(), Some("gemini"));
        assert_eq!(installed(None, &["gemini", "gemini-cli"]), None);
    }

    #[test]
    fn the_first_on_the_path_is_the_one_taken() {
        let (first, second) = (TempDir::new(), TempDir::new());
        let manifest = Some(r#"{"bin": {"gemini": "dist/gemini.js"}}"#);
        let first = npm(&first, manifest, &["gemini"]);
        let second = npm(&second, manifest, &["gemini"]);
        let gemini = agents(Vec::new(), &[&second, &first]).of(Some(GEMINI));
        assert_eq!(gemini.program, Program::Installed(second.join("gemini")));
    }

    #[test]
    fn a_program_cox_would_download_runs_from_the_path_when_it_is_there() {
        let folder = TempDir::new();
        let opencode = agents(Vec::new(), &[&folder]).of(Some("registry:opencode"));
        assert_eq!(
            opencode.command,
            args("OPENCODE_MODE=acp ./dist/opencode acp")
        );
        assert!(matches!(opencode.program, Program::Downloaded(_)));

        let file = folder.join("opencode");
        program(&file);
        let opencode = agents(Vec::new(), &[&folder]).of(Some("registry:opencode"));
        assert_eq!(
            opencode.command,
            ["OPENCODE_MODE=acp", file.to_str().unwrap(), "acp"]
        );
        assert_eq!(opencode.program, Program::Installed(file));
    }

    #[test]
    fn a_package_uvx_runs_is_found_by_its_name() {
        let folder = TempDir::new();
        let file = folder.join("fast-agent-acp");
        program(&file);
        let agent = agents(Vec::new(), &[&folder]).of(Some("registry:fast-agent"));
        assert_eq!(agent.command, [file.to_str().unwrap(), "-x"]);
        assert_eq!(agent.program, Program::Installed(file));
    }

    #[test]
    fn the_humans_agent_that_runs_the_same_hides_the_registrys() {
        let prefix = TempDir::new();
        let bin = npm(&prefix, None, &["gemini"]);
        let listed = |own: Vec<Known>| -> Vec<(String, String)> {
            agents(own, &[&bin])
                .all()
                .into_iter()
                .filter(|known| known.name == "Gemini CLI")
                .map(|known| (known.id, known.command.join(" ")))
                .collect()
        };
        let link = bin.join("gemini");
        let link = link.to_str().unwrap();
        assert_eq!(
            listed(Vec::new()),
            [(GEMINI.to_owned(), format!("GEMINI_MODE=acp {link} --acp"))]
        );
        // By the package it runs, and by the program found installed.
        let package = "npx -y @google/gemini-cli --acp";
        assert_eq!(
            listed(vec![own("Mine", package)]),
            [("Mine".to_owned(), package.to_owned())]
        );
        let program = format!("A=1 {link} --acp");
        assert_eq!(
            listed(vec![own("Mine", &program)]),
            [("Mine".to_owned(), program)]
        );
    }

    #[test]
    fn with_no_path_to_look_on_nothing_is_found() {
        let prefix = TempDir::new();
        npm(&prefix, None, &["gemini"]);
        let listed = registry_for(REGISTRY_JSON, "here").unwrap();
        let agents = Agents::new(Vec::new(), Vec::new(), listed.clone());
        agents.locate();
        assert_eq!(agents.of(Some(GEMINI)).command, args(NPX_GEMINI));
        // A folder that is not absolute is not looked in.
        let agents = Agents::new(Vec::new(), Vec::new(), listed).on_path(OsString::from(":.:bin"));
        assert_eq!(agents.of(Some(GEMINI)).command, args(NPX_GEMINI));
    }

    #[test]
    fn looking_again_finds_a_program_installed_since_and_misses_one_taken_away() {
        let prefix = TempDir::new();
        let bin = prefix.join("bin");
        std::fs::create_dir(&bin).unwrap();
        let agents = agents(Vec::new(), &[&bin]);
        assert_eq!(agents.of(Some(GEMINI)).program, Program::Named);

        npm(&prefix, None, &["gemini"]);
        assert_eq!(agents.of(Some(GEMINI)).program, Program::Named);
        agents.locate();
        let link = bin.join("gemini");
        assert_eq!(
            agents.of(Some(GEMINI)).program,
            Program::Installed(link.clone())
        );

        std::fs::remove_file(link).unwrap();
        agents.locate();
        assert_eq!(agents.of(Some(GEMINI)).command, args(NPX_GEMINI));

        // The registry, as it arrives, is looked for too.
        program(&bin.join("opencode"));
        agents.list(registry_for(REGISTRY_JSON, "here").unwrap());
        assert_eq!(
            agents.of(Some("registry:opencode")).program,
            Program::Installed(bin.join("opencode"))
        );
    }

    /// Two installs of `@google/gemini-cli`, each as `npm install -g`
    /// makes one, and their links, in the order the agents look in them.
    fn two_installs(scratch: &Path) -> (Agents, PathBuf, PathBuf) {
        let manifest = Some(r#"{"bin": {"gemini": "dist/gemini.js"}}"#);
        let first = npm(&scratch.join("first"), manifest, &["gemini"]);
        let second = npm(&scratch.join("second"), manifest, &["gemini"]);
        let agents = agents(Vec::new(), &[&first, &second]);
        (agents, first.join("gemini"), second.join("gemini"))
    }

    fn choose(id: &str, choice: Option<&Choice>) {
        binaries::choose(Kind::Agent, id, choice).unwrap();
    }

    #[test]
    fn every_install_of_an_agent_is_a_candidate_and_the_first_runs() {
        crate::testing::scratch::data();
        let scratch = TempDir::new();
        let (agents, first, second) = two_installs(&scratch);
        let binary = agents.binary(GEMINI).unwrap();
        let paths: Vec<&Path> = (binary.candidates.iter())
            .map(|candidate| candidate.path.as_path())
            .collect();
        assert_eq!(paths, [first.as_path(), second.as_path()]);
        assert_eq!(binary.managed, Managed::Runner("npx".to_owned()));
        assert_eq!(binary.runs, Runs::At(0));
        assert_eq!(
            agents.of(Some(GEMINI)).program,
            Program::Installed(first.clone())
        );
        assert_eq!(agents.binary("registry:none"), None);
    }

    #[test]
    fn of_two_installs_the_one_the_human_chose_runs_until_it_is_gone() {
        crate::testing::scratch::data();
        let scratch = TempDir::new();
        let (agents, first, second) = two_installs(&scratch);

        choose(GEMINI, Some(&Choice::At(second.clone())));
        // The choice holds from when Cox next looks, as a chat starts.
        assert_eq!(
            agents.of(Some(GEMINI)).program,
            Program::Installed(first.clone())
        );
        agents.locate();
        let gemini = agents.of(Some(GEMINI));
        assert_eq!(
            gemini.command,
            ["GEMINI_MODE=acp", second.to_str().unwrap(), "--acp"]
        );
        assert_eq!(gemini.program, Program::Installed(second.clone()));
        assert_eq!(agents.binary(GEMINI).unwrap().runs, Runs::At(1));

        // Once the program chosen is gone, the first runs again, and the
        // choice stays in the file, for when it is back.
        std::fs::remove_file(&second).unwrap();
        agents.locate();
        assert_eq!(
            agents.of(Some(GEMINI)).program,
            Program::Installed(first.clone())
        );
        assert_eq!(
            binaries::chosen(Kind::Agent, GEMINI),
            Some(Choice::At(second))
        );

        choose(GEMINI, None);
        agents.locate();
        assert_eq!(agents.of(Some(GEMINI)).program, Program::Installed(first));
    }

    #[test]
    fn what_cox_fetches_runs_over_an_install_when_the_human_chose_it() {
        crate::testing::scratch::data();
        let scratch = TempDir::new();
        let (agents, first, _) = two_installs(&scratch);
        program(&scratch.join("first/bin/opencode"));
        agents.locate();
        let opencode = "registry:opencode";
        assert_eq!(
            agents.of(Some(opencode)).program,
            Program::Installed(scratch.join("first/bin/opencode"))
        );

        choose(GEMINI, Some(&Choice::Managed));
        choose(opencode, Some(&Choice::Managed));
        agents.locate();
        let gemini = agents.of(Some(GEMINI));
        assert_eq!(gemini.command, args(NPX_GEMINI));
        assert_eq!(gemini.program, Program::Named);
        let binary = agents.binary(GEMINI).unwrap();
        assert_eq!(binary.runs, Runs::Managed);
        assert_eq!(binary.candidates[0].path, first);

        // One Cox downloads, not downloaded yet, is downloaded as it
        // starts, as it is with nothing installed.
        assert!(matches!(
            agents.of(Some(opencode)).program,
            Program::Downloaded(_)
        ));
        let binary = agents.binary(opencode).unwrap();
        assert_eq!(binary.runs, Runs::Managed);
        assert_eq!(
            binary.managed,
            Managed::Download {
                version: "1.2.3".to_owned(),
                installed: None
            }
        );
    }

    #[test]
    fn the_humans_agent_runs_the_program_they_chose_of_those_its_command_names() {
        crate::testing::scratch::data();
        let scratch = TempDir::new();
        let (first, second) = (scratch.join("first"), scratch.join("second"));
        program(&first.join("my-agent"));
        program(&second.join("my-agent"));
        let agents = agents(vec![own("Mine", "A=1 my-agent --acp")], &[&first, &second]);
        let binary = agents.binary("Mine").unwrap();
        let paths: Vec<&Path> = (binary.candidates.iter())
            .map(|candidate| candidate.path.as_path())
            .collect();
        assert_eq!(paths, [first.join("my-agent"), second.join("my-agent")]);
        assert_eq!((binary.managed, binary.runs), (Managed::None, Runs::At(0)));
        // With no choice, its command runs as it is written.
        assert_eq!(agents.of(Some("Mine")).command, args("A=1 my-agent --acp"));

        choose("Mine", Some(&Choice::At(second.join("my-agent"))));
        agents.locate();
        assert_eq!(
            agents.of(Some("Mine")).command,
            ["A=1", second.join("my-agent").to_str().unwrap(), "--acp"]
        );
        assert_eq!(agents.binary("Mine").unwrap().runs, Runs::At(1));
    }

    #[test]
    fn the_humans_agent_whose_command_gives_a_path_has_that_one_program() {
        let scratch = TempDir::new();
        let file = scratch.join("tools/my-agent");
        program(&file);
        program(&scratch.join("bin/my-agent"));
        let command = format!("{} --acp", file.display());
        let agents = agents(vec![own("Mine", &command)], &[&scratch.join("bin")]);
        let binary = agents.binary("Mine").unwrap();
        assert_eq!(binary.candidates.len(), 1);
        assert_eq!(binary.candidates[0].path, file);
        assert_eq!(agents.of(Some("Mine")).command, args(&command));
    }

    #[test]
    fn an_agent_turned_off_is_not_offered_but_a_chat_that_talks_to_it_keeps_it() {
        crate::testing::scratch::data();
        let folder = TempDir::new();
        let listed = registry_for(REGISTRY_JSON, "here").unwrap();
        let own = vec![own("First", "first-agent"), own("Mine", "my-agent")];
        let agents = Agents::named("First", own, listed).on_path(folder.as_os_str().to_owned());
        let ids = |offered: Vec<Known>| -> Vec<String> {
            offered.into_iter().map(|known| known.id).collect()
        };
        let all = ids(agents.all());
        assert_eq!(all[..2], ["First", "Mine"]);
        assert_eq!(ids(agents.offered()), all, "every agent is on at first");

        for id in ["First", "Mine", GEMINI] {
            crate::programs::agents::set_agent_off(id, true).unwrap();
        }
        agents.locate();
        // The first, which a new chat talks to, is offered all the same.
        assert_eq!(
            ids(agents.offered()),
            ["First", "registry:fast-agent", "registry:opencode"]
        );
        assert_eq!(ids(agents.all()), all);
        // Every agent is told with whether it is off, in the same order.
        let off: Vec<(String, bool)> = agents
            .with_off()
            .into_iter()
            .map(|(known, off)| (known.id, off))
            .collect();
        let told: Vec<(String, bool)> = all
            .iter()
            .map(|id| (id.clone(), ["Mine", GEMINI].contains(&id.as_str())))
            .collect();
        assert_eq!(off, told);
        assert_eq!(agents.of(Some("Mine")).id, "Mine");
        assert_eq!(agents.of(Some(GEMINI)).name, "Gemini CLI");
        assert_eq!(
            agents.named_as("gemini cli").map(|known| known.id),
            Ok(GEMINI.to_owned())
        );
        assert_eq!(
            agents.named_as("none"),
            Err("Cox knows no agent `none`: it knows `First`, `fast-agent`, `OpenCode`".to_owned())
        );
        // A chat that talks to one turned off still has it to choose.
        assert_eq!(
            ids(agents.offered_to(GEMINI)),
            ["First", GEMINI, "registry:fast-agent", "registry:opencode"]
        );

        crate::programs::agents::set_agent_off("Mine", false).unwrap();
        agents.locate();
        assert_eq!(ids(agents.offered())[..2], ["First", "Mine"]);
    }

    #[test]
    fn only_an_agent_cox_downloads_is_installed_ahead_of_its_first_start() {
        let folder = TempDir::new();
        let agents = agents(Vec::new(), &[&folder]);
        let error = agents.install(GEMINI, &|_| {}).unwrap_err();
        assert!(error.to_string().contains(GEMINI), "{error}");
    }
}
