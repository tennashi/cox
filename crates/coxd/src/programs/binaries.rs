//! Which program on this machine runs an agent, a language server or a
//! tool (see [`crate::programs::tools`]). Whether Cox offers one is one thing; which
//! of its programs runs is another, and this is the second: every program
//! of it found here (see [`on_path`]), what Cox itself can fetch of it
//! ([`Managed`]), and the one the human chose of those ([`Choice`]),
//! which `settings.json` keeps, as
//!
//! ```json
//! "binaries": {
//!   "agents": { "registry:gemini": "/opt/homebrew/bin/gemini" },
//!   "servers": { "rust-analyzer": "managed" },
//!   "tools": { "java": "/opt/homebrew/opt/openjdk/bin/java" }
//! }
//! ```
//!
//! One rule says which runs, for all of them alike ([`resolve`]).
//! A choice that no longer holds, as of a program since taken away, stays
//! in the file, and what would run with none runs meanwhile.

use std::collections::{HashMap, HashSet};
use std::ffi::OsStr;
use std::fmt;
use std::path::{Path, PathBuf};
use std::time::Duration;

use anyhow::Context as _;
use serde_json::{Map, Value};

use crate::host::storage::Kept;

/// What `settings.json` keeps the choices as.
const KEY: &str = "binaries";

/// What a choice of what Cox manages is kept as, which no path is, a
/// choice of a program being an absolute one.
const MANAGED: &str = "managed";

/// How long a program has to say its version.
const SAYS_ITS_VERSION_WITHIN: Duration = Duration::from_secs(3);

/// Where a program is from, as its path tells.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Source {
    /// Cox's own, among what it downloads.
    Managed,
    Homebrew,
    Cargo,
    Mise,
    Go,
    /// The system's, as in `/usr/bin`.
    System,
    /// Somewhere else on the `PATH`.
    Path,
    /// Where the environment variable of this name says, which runs
    /// whatever was chosen.
    Variable(&'static str),
    /// Somewhere that is none of these, as this word says: a tool's own
    /// folder, or where the human said.
    Other(&'static str),
}

impl Source {
    /// Where the program at `path` is from.
    #[must_use]
    pub fn of(path: &Path) -> Self {
        let managed = [Kept::Downloads, Kept::ServerDownloads]
            .into_iter()
            .filter_map(crate::host::storage::path)
            .any(|folder| path.starts_with(folder));
        if managed {
            return Self::Managed;
        }
        let parts: Vec<String> = path
            .iter()
            .map(|part| part.to_string_lossy().to_lowercase())
            .collect();
        let has = |name: &str| parts.iter().any(|part| part == name);
        if has("mise") {
            Self::Mise
        } else if has(".cargo") || parts.windows(2).any(|pair| pair == ["cargo", "bin"]) {
            Self::Cargo
        } else if has("cellar") || parts.iter().any(|part| part.contains("brew")) {
            Self::Homebrew
        } else if parts.windows(2).any(|pair| pair == ["go", "bin"]) {
            Self::Go
        } else if path.starts_with("/usr/bin") || path.starts_with("/bin") {
            Self::System
        } else {
            Self::Path
        }
    }
}

impl fmt::Display for Source {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::Managed => "Managed",
            Self::Homebrew => "Homebrew",
            Self::Cargo => "cargo",
            Self::Mise => "mise",
            Self::Go => "go",
            Self::System => "system",
            Self::Path => "PATH",
            Self::Variable(said) | Self::Other(said) => said,
        })
    }
}

/// A program found on this machine.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Candidate {
    pub source: Source,
    /// Where it is, as the `PATH` has it, links and all.
    pub path: PathBuf,
    /// What it says its version is, once it was asked (see
    /// [`Binary::versioned`]).
    pub version: Option<String>,
}

impl AsRef<Path> for Candidate {
    fn as_ref(&self) -> &Path {
        &self.path
    }
}

/// What the human chose to run.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Choice {
    /// What Cox manages.
    Managed,
    /// The program at this path, an absolute one.
    At(PathBuf),
}

/// What a choice is of.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    /// An agent, by the id Cox keeps it by.
    Agent,
    /// A language server, by its name.
    Server,
    /// A tool, by its name (see [`crate::programs::tools::Tool`]).
    Tool,
}

impl Kind {
    /// What `settings.json` keeps the choices of this kind under.
    fn key(self) -> &'static str {
        match self {
            Self::Agent => "agents",
            Self::Server => "servers",
            Self::Tool => "tools",
        }
    }
}

/// What Cox itself can fetch of an agent or a server.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Managed {
    /// Nothing: only what is on this machine runs.
    None,
    /// A runner, such as `npx`, fetches it as it runs: there is nothing to
    /// install.
    Runner(String),
    /// Cox downloads it, at `version`, and it is at `installed` once it
    /// has.
    Download {
        version: String,
        installed: Option<PathBuf>,
    },
}

/// What runs with no choice, or with one that no longer holds.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Prefers {
    /// The first program on the `PATH`, or else what Cox manages: an
    /// agent, whose program the human installed to have it run.
    Path,
    /// What Cox manages, or else the first program on the `PATH`: a
    /// language server, whose download is the one Cox knows to work.
    Managed,
}

/// Which runs.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Runs {
    /// What Cox manages.
    Managed,
    /// The program found, by where it is among those found.
    At(usize),
    /// Nothing: none was found, and Cox manages none.
    Nothing,
}

impl Runs {
    /// The program of `found` to name in place of the one a command
    /// names, for it to run this: none for the first, which the command
    /// runs as it is written, and none for what is not among them.
    #[must_use]
    pub fn named<P: AsRef<Path>>(self, found: &[P]) -> Option<&Path> {
        match self {
            Self::At(at) if at > 0 => found.get(at).map(AsRef::as_ref),
            Self::At(_) | Self::Managed | Self::Nothing => None,
        }
    }
}

/// Which runs, of `found`, the programs on this machine in the order of
/// the `PATH`, and `managed`, what Cox can fetch: what `choice` names,
/// while it is still there to run, or else what `prefers` says.
#[must_use]
pub fn resolve<P: AsRef<Path>>(
    found: &[P],
    managed: &Managed,
    choice: Option<&Choice>,
    prefers: Prefers,
) -> Runs {
    let first = (!found.is_empty()).then_some(Runs::At(0));
    let managed = (*managed != Managed::None).then_some(Runs::Managed);
    let chosen = match choice {
        Some(Choice::At(path)) => found
            .iter()
            .position(|found| found.as_ref() == path)
            .map(Runs::At),
        Some(Choice::Managed) => managed,
        None => None,
    };
    let preferred = match prefers {
        Prefers::Path => first.or(managed),
        Prefers::Managed => managed.or(first),
    };
    chosen.or(preferred).unwrap_or(Runs::Nothing)
}

/// The programs of an agent or a server, and which runs.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Binary {
    /// Every program of it on this machine, in the order of the `PATH`.
    pub candidates: Vec<Candidate>,
    /// What Cox can fetch of it, which is none of `candidates`.
    pub managed: Managed,
    /// Which runs: [`Runs::At`] counts in `candidates`.
    pub runs: Runs,
}

impl Binary {
    /// `found`, the programs on this machine in the order of the `PATH`,
    /// and `managed`, with which of them runs (see [`resolve`]).
    #[must_use]
    pub fn of(
        found: Vec<PathBuf>,
        managed: Managed,
        choice: Option<&Choice>,
        prefers: Prefers,
    ) -> Self {
        let runs = resolve(&found, &managed, choice, prefers);
        let candidates = found
            .into_iter()
            .map(|path| Candidate {
                source: Source::of(&path),
                path,
                version: None,
            })
            .collect();
        Self {
            candidates,
            managed,
            runs,
        }
    }

    /// The same, with the version each program says it is (see
    /// [`version`]). It runs every one of them, so it is for a thread of
    /// its own, not for where the window draws.
    #[must_use]
    pub fn versioned(self) -> Self {
        self.versioned_by(version)
    }

    /// The same, with the version `read` reads of each program.
    #[must_use]
    pub fn versioned_by(mut self, read: impl Fn(&Path) -> Option<String>) -> Self {
        for candidate in &mut self.candidates {
            candidate.version = read(&candidate.path);
        }
        self
    }

    /// The program found that runs, unless what Cox manages does, or
    /// nothing.
    #[must_use]
    pub fn running(&self) -> Option<&Candidate> {
        match self.runs {
            Runs::At(at) => self.candidates.get(at),
            Runs::Managed | Runs::Nothing => None,
        }
    }

    /// The environment variable that says which runs, when one does: no
    /// choice changes it while it is set.
    #[must_use]
    pub fn named(&self) -> Option<&'static str> {
        match self.candidates.first()?.source {
            Source::Variable(variable) => Some(variable),
            _ => None,
        }
    }
}

/// The programs named `name` on `path`, a `PATH`, in its order: every one
/// a shell could run by that name, each file once, however many folders
/// or links lead to it. A folder that is not absolute is not looked in,
/// since it would be read from wherever Cox runs.
#[must_use]
pub fn on_path(name: &OsStr, path: &OsStr) -> Vec<PathBuf> {
    let folders: Vec<PathBuf> = std::env::split_paths(path)
        .filter(|folder| folder.is_absolute())
        .collect();
    in_folders(name, &folders)
}

/// The programs named `name` in `folders`, in their order, each file
/// once.
pub(crate) fn in_folders(name: &OsStr, folders: &[PathBuf]) -> Vec<PathBuf> {
    each_once(folders.iter().map(|folder| folder.join(name)))
}

/// Those of `files` that are programs, in their order, each file once,
/// however many of them lead to it.
pub(crate) fn each_once(files: impl IntoIterator<Item = PathBuf>) -> Vec<PathBuf> {
    let mut seen = HashSet::new();
    files
        .into_iter()
        .filter(|file| crate::programs::agents::check::runs(file))
        .filter(|file| file.canonicalize().is_ok_and(|file| seen.insert(file)))
        .collect()
}

/// The programs `program` may run, as a command names its program: every
/// one of that name on `path`, a `PATH`, or, for a path, the one there,
/// from `here` when it is relative, if it is a program.
#[must_use]
pub fn programs(program: &str, path: &OsStr, here: &Path) -> Vec<PathBuf> {
    if program.contains('/') {
        return crate::programs::agents::check::find(program, None, here)
            .into_iter()
            .collect();
    }
    on_path(OsStr::new(program), path)
}

/// What the program at `path` says its version is, to `--version`: the
/// first word of what it says that reads as a version, or none when it
/// does not run, says none, or takes too long. It runs the program, so it
/// is not for where the window draws.
#[must_use]
pub fn version(path: &Path) -> Option<String> {
    let said = crate::programs::process::run_with_deadline(
        std::process::Command::new(path).arg("--version"),
        None,
        SAYS_ITS_VERSION_WITHIN,
        |_| {},
    )
    .ok()?;
    version_in(&String::from_utf8_lossy(&said.stdout))
        .or_else(|| version_in(&String::from_utf8_lossy(&said.stderr)))
}

/// The first word of `said` that reads as a version: digits first, past a
/// `v`, with a `.` or a `-` in it, as `1.92.0`, `v0.21.0` or `2026-12-15`.
fn version_in(said: &str) -> Option<String> {
    said.split_whitespace()
        .map(|word| word.trim_matches(|c: char| !c.is_ascii_alphanumeric()))
        .map(|word| {
            word.strip_prefix('v')
                .filter(|rest| rest.starts_with(|c: char| c.is_ascii_digit()))
                .unwrap_or(word)
        })
        .find(|word| word.starts_with(|c: char| c.is_ascii_digit()) && word.contains(['.', '-']))
        .map(str::to_owned)
}

/// What the human chose to run as `id`, of `kind`, if anything.
#[must_use]
pub fn chosen(kind: Kind, id: &str) -> Option<Choice> {
    choices(kind).remove(id)
}

/// Every choice of `kind` the human made, each by its id.
#[must_use]
pub fn choices(kind: Kind) -> HashMap<String, Choice> {
    choices_in(crate::settings::kept(KEY).as_ref(), kind)
}

/// Keeps `choice` as what runs as `id`, of `kind`, or, with none, no
/// choice, so that what Cox prefers runs.
///
/// # Errors
///
/// When the program chosen is not named by an absolute path, or
/// `settings.json` cannot be read as settings or written.
pub fn choose(kind: Kind, id: &str, choice: Option<&Choice>) -> anyhow::Result<()> {
    let written = match choice {
        Some(Choice::Managed) => Some(MANAGED.to_owned()),
        Some(Choice::At(path)) => {
            anyhow::ensure!(
                path.is_absolute(),
                "{} is not an absolute path",
                path.display()
            );
            let path = path.to_str().with_context(|| {
                format!("{} cannot be written in settings.json", path.display())
            })?;
            Some(path.to_owned())
        }
        None => None,
    };
    let kept = with_choice(crate::settings::kept(KEY), kind, id, written);
    crate::settings::keep(KEY, kept)
}

/// The choices of `kind` in `kept`, what `settings.json` keeps of them.
/// What is no choice, as a path that is not absolute, is left out.
fn choices_in(kept: Option<&Value>, kind: Kind) -> HashMap<String, Choice> {
    let of_kind = kept
        .and_then(|kept| kept.get(kind.key()))
        .and_then(Value::as_object);
    of_kind
        .into_iter()
        .flatten()
        .filter_map(|(id, choice)| {
            let choice = match choice.as_str()? {
                MANAGED => Choice::Managed,
                path if Path::new(path).is_absolute() => Choice::At(PathBuf::from(path)),
                _ => return None,
            };
            Some((id.clone(), choice))
        })
        .collect()
}

/// `kept`, what `settings.json` keeps of the choices, with `choice` as
/// the one of `id`, of `kind`, or without one: none once it holds no
/// choice at all.
fn with_choice(kept: Option<Value>, kind: Kind, id: &str, choice: Option<String>) -> Option<Value> {
    let mut kept = match kept {
        Some(Value::Object(kept)) => kept,
        _ => Map::new(),
    };
    let mut of_kind = match kept.remove(kind.key()) {
        Some(Value::Object(of_kind)) => of_kind,
        _ => Map::new(),
    };
    match choice {
        Some(choice) => of_kind.insert(id.to_owned(), Value::String(choice)),
        None => of_kind.remove(id),
    };
    if !of_kind.is_empty() {
        kept.insert(kind.key().to_owned(), Value::Object(of_kind));
    }
    (!kept.is_empty()).then_some(Value::Object(kept))
}

#[cfg(test)]
mod tests {
    use std::os::unix::fs::{PermissionsExt as _, symlink};

    use super::*;
    use crate::testing::TempDir;

    /// Writes a program at `file` that says `says`, making the folders it
    /// is in.
    fn program(file: &Path, says: &str) {
        std::fs::create_dir_all(file.parent().unwrap()).unwrap();
        std::fs::write(file, format!("#!/bin/sh\necho '{says}'\n")).unwrap();
        std::fs::set_permissions(file, std::fs::Permissions::from_mode(0o755)).unwrap();
    }

    #[test]
    fn what_runs_is_the_choice_while_it_holds_or_else_what_is_preferred() {
        let found = [PathBuf::from("/a/tool"), PathBuf::from("/b/tool")];
        let none: [PathBuf; 0] = [];
        let download = Managed::Download {
            version: "1.0".to_owned(),
            installed: None,
        };
        let runner = Managed::Runner("npx".to_owned());
        let at = |path: &str| Some(Choice::At(PathBuf::from(path)));
        let managed = || Some(Choice::Managed);
        let runs = |found: &[PathBuf], managed: &Managed, choice: Option<Choice>, prefers| {
            resolve(found, managed, choice.as_ref(), prefers)
        };
        let (path, cox) = (Prefers::Path, Prefers::Managed);
        let table = [
            // With no choice, an agent runs the PATH's first, a server
            // what Cox manages.
            (runs(&found, &download, None, path), Runs::At(0)),
            (runs(&found, &download, None, cox), Runs::Managed),
            (runs(&none, &runner, None, path), Runs::Managed),
            (runs(&found, &Managed::None, None, cox), Runs::At(0)),
            (runs(&none, &Managed::None, None, path), Runs::Nothing),
            (runs(&none, &Managed::None, None, cox), Runs::Nothing),
            // A program chosen runs, over what is preferred.
            (runs(&found, &download, at("/b/tool"), path), Runs::At(1)),
            (runs(&found, &download, at("/b/tool"), cox), Runs::At(1)),
            // What Cox manages, chosen, runs over the PATH's.
            (runs(&found, &runner, managed(), path), Runs::Managed),
            (runs(&found, &download, managed(), path), Runs::Managed),
            // A choice that no longer holds gives way to what is
            // preferred.
            (runs(&found, &download, at("/gone/tool"), path), Runs::At(0)),
            (
                runs(&found, &download, at("/gone/tool"), cox),
                Runs::Managed,
            ),
            (runs(&found, &Managed::None, managed(), path), Runs::At(0)),
            (runs(&none, &Managed::None, managed(), cox), Runs::Nothing),
        ];
        for (row, (ran, expected)) in table.into_iter().enumerate() {
            assert_eq!(ran, expected, "row {row}");
        }
    }

    #[test]
    fn a_command_names_another_program_only_for_one_past_the_paths_first() {
        let found = [PathBuf::from("/a/tool"), PathBuf::from("/b/tool")];
        assert_eq!(Runs::At(0).named(&found), None);
        assert_eq!(Runs::At(1).named(&found), Some(Path::new("/b/tool")));
        assert_eq!(Runs::Managed.named(&found), None);
        assert_eq!(Runs::Nothing.named(&found), None);
    }

    #[test]
    fn every_program_of_a_name_on_the_path_is_found_each_file_once() {
        let scratch = TempDir::new();
        let (first, second, linked) = (
            scratch.join("first"),
            scratch.join("second"),
            scratch.join("linked"),
        );
        program(&first.join("tool"), "1.0.0");
        program(&second.join("tool"), "2.0.0");
        program(&second.join("other"), "3.0.0");
        std::fs::create_dir(&linked).unwrap();
        symlink(first.join("tool"), linked.join("tool")).unwrap();
        std::fs::write(scratch.join("tool"), "not a program").unwrap();
        let path = std::env::join_paths([
            Path::new("relative"),
            Path::new("."),
            &scratch.join("missing"),
            scratch.path(),
            &linked,
            &second,
            &first,
            &second,
        ])
        .unwrap();

        // The link comes first on the PATH, so it is how its file is
        // named, and the folder it leads into names it no second time.
        assert_eq!(
            on_path(OsStr::new("tool"), &path),
            [linked.join("tool"), second.join("tool")]
        );
        assert_eq!(on_path(OsStr::new("other"), &path), [second.join("other")]);
        assert_eq!(on_path(OsStr::new("none"), &path), Vec::<PathBuf>::new());
        assert_eq!(
            on_path(OsStr::new("tool"), OsStr::new("")),
            Vec::<PathBuf>::new()
        );
    }

    #[test]
    fn a_folder_of_the_path_that_is_not_absolute_is_not_looked_in() {
        let scratch = TempDir::new();
        program(&scratch.join("bin/tool"), "1.0.0");
        let here = std::env::current_dir().unwrap();
        let relative = pathdiff(&scratch.join("bin"), &here);
        assert!(
            relative.join("tool").exists(),
            "the folder is there from here"
        );
        assert_eq!(
            on_path(OsStr::new("tool"), relative.as_os_str()),
            Vec::<PathBuf>::new()
        );
    }

    /// `to`, an absolute folder, as it is named from `from`, another.
    fn pathdiff(to: &Path, from: &Path) -> PathBuf {
        from.components()
            .skip(1)
            .map(|_| Path::new(".."))
            .chain(std::iter::once(to.strip_prefix("/").unwrap()))
            .collect()
    }

    #[test]
    fn a_command_that_gives_a_path_has_that_one_program() {
        let scratch = TempDir::new();
        program(&scratch.join("bin/tool"), "1.0.0");
        program(&scratch.join("elsewhere/tool"), "2.0.0");
        let path = scratch.join("elsewhere");
        let found = |named: &str| programs(named, path.as_os_str(), &scratch);
        assert_eq!(found("tool"), [scratch.join("elsewhere/tool")]);
        assert_eq!(found("bin/tool"), [scratch.join("bin/tool")]);
        let absolute = scratch.join("bin/tool");
        assert_eq!(found(absolute.to_str().unwrap()), [absolute]);
        assert_eq!(found("bin/gone"), Vec::<PathBuf>::new());
    }

    #[test]
    fn a_program_is_asked_its_version() {
        let scratch = TempDir::new();
        let tool = scratch.join("tool");
        program(&tool, "tool 1.92.0 (abc123 2026-01-02)");
        assert_eq!(version(&tool).as_deref(), Some("1.92.0"));
        program(&tool, "no version here");
        assert_eq!(version(&tool), None);
        assert_eq!(version(&scratch.join("gone")), None);
    }

    #[test]
    fn the_first_word_that_reads_as_a_version_is_the_version() {
        let version = |said| version_in(said);
        assert_eq!(
            version("rust-analyzer 1.92.0 (abc 2026-01-02)").as_deref(),
            Some("1.92.0")
        );
        assert_eq!(
            version("golang.org/x/tools/gopls v0.21.0").as_deref(),
            Some("0.21.0")
        );
        assert_eq!(
            version("rust-analyzer 2026-12-15").as_deref(),
            Some("2026-12-15")
        );
        assert_eq!(
            version("codex-acp, version 0.9.1.").as_deref(),
            Some("0.9.1")
        );
        assert_eq!(version("0.14.2\nmore").as_deref(), Some("0.14.2"));
        assert_eq!(version("vim 9"), None);
        assert_eq!(version(""), None);
    }

    #[test]
    fn a_program_is_from_where_its_path_tells() {
        let of = |path: &str| Source::of(Path::new(path)).to_string();
        assert_eq!(of("/opt/homebrew/bin/gopls"), "Homebrew");
        assert_eq!(of("/home/linuxbrew/.linuxbrew/bin/gopls"), "Homebrew");
        assert_eq!(of("/Users/me/.cargo/bin/rust-analyzer"), "cargo");
        assert_eq!(of("/usr/local/cargo/bin/rust-analyzer"), "cargo");
        assert_eq!(
            of("/Users/me/.local/share/mise/installs/node/24.2.0/bin/gemini"),
            "mise"
        );
        assert_eq!(of("/Users/me/go/bin/gopls"), "go");
        assert_eq!(of("/usr/bin/clangd"), "system");
        assert_eq!(of("/usr/local/bin/tool"), "PATH");
        assert_eq!(of("/Users/me/.local/bin/tool"), "PATH");
    }

    #[test]
    fn a_program_among_what_cox_downloads_is_managed() {
        crate::testing::scratch::data();
        let agents = crate::host::storage::path(Kept::Downloads).unwrap();
        let servers = crate::host::storage::path(Kept::ServerDownloads).unwrap();
        assert_eq!(Source::of(&agents.join("amp/1.0.0/amp")), Source::Managed);
        assert_eq!(
            Source::of(&servers.join("gopls/v0.24.0/gopls")),
            Source::Managed
        );
    }

    #[test]
    fn a_choice_is_kept_read_back_and_taken_away() {
        crate::testing::scratch::data();
        assert_eq!(chosen(Kind::Agent, "registry:gemini"), None);

        let gemini = Choice::At(PathBuf::from("/opt/homebrew/bin/gemini"));
        choose(Kind::Agent, "registry:gemini", Some(&gemini)).unwrap();
        choose(Kind::Server, "rust-analyzer", Some(&Choice::Managed)).unwrap();
        let java = Choice::At(PathBuf::from("/usr/bin/java"));
        choose(Kind::Tool, "java", Some(&java)).unwrap();
        assert_eq!(chosen(Kind::Tool, "java"), Some(java));
        choose(Kind::Tool, "java", None).unwrap();
        assert_eq!(chosen(Kind::Agent, "registry:gemini"), Some(gemini));
        assert_eq!(chosen(Kind::Server, "rust-analyzer"), Some(Choice::Managed));
        // A choice is of its kind alone.
        assert_eq!(chosen(Kind::Server, "registry:gemini"), None);
        assert_eq!(
            crate::settings::kept(KEY),
            Some(serde_json::json!({
                "agents": {"registry:gemini": "/opt/homebrew/bin/gemini"},
                "servers": {"rust-analyzer": "managed"},
            }))
        );

        choose(Kind::Server, "rust-analyzer", None).unwrap();
        assert_eq!(chosen(Kind::Server, "rust-analyzer"), None);
        assert_eq!(
            crate::settings::kept(KEY),
            Some(serde_json::json!({
                "agents": {"registry:gemini": "/opt/homebrew/bin/gemini"},
            }))
        );
        assert_eq!(choices(Kind::Agent).len(), 1);

        // With the last choice gone, so is the key.
        choose(Kind::Agent, "registry:gemini", None).unwrap();
        assert_eq!(crate::settings::kept(KEY), None);
    }

    #[test]
    fn a_program_chosen_by_a_path_that_is_not_absolute_is_refused() {
        crate::testing::scratch::data();
        let relative = Choice::At(PathBuf::from("bin/gemini"));
        assert!(choose(Kind::Agent, "registry:gemini", Some(&relative)).is_err());
        assert_eq!(crate::settings::kept(KEY), None);
        // One a human wrote so is no choice.
        let kept = serde_json::json!({"agents": {"a": "bin/gemini", "b": 1, "c": "managed"}});
        assert_eq!(
            choices_in(Some(&kept), Kind::Agent),
            HashMap::from([("c".to_owned(), Choice::Managed)])
        );
    }
}
