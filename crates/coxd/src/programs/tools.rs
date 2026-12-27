//! The tools Cox runs beside the agents and the language servers: `ael`
//! and `kcl`, which read a repository's map, and `quint`, Apalache's jar
//! and `java`, which check a contract's model.
//!
//! One table says what holds of each ([`Tool`]): what it is called and
//! what it is for, the environment variable that names it, where it is
//! looked for on this machine, what fetches it when it is not here, and
//! how its version is read. From it [`Tool::binary`] answers every one
//! found, and which runs (see [`crate::programs::binaries`]), going by the choice
//! `settings.json` keeps as `binaries.tools.<name>`. What runs a tool
//! goes by that same answer ([`Tool::program`], [`quints`], [`java`],
//! [`jar`]), so that the settings screen shows what runs.
//!
//! The environment variable of a tool wins over the choice, as it did
//! before there was one. Where the tools are looked for is given
//! ([`Around`]), so that a test looks in folders of its own.

use std::cell::RefCell;
use std::collections::HashMap;
use std::ffi::{OsStr, OsString};
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::Duration;

use anyhow::anyhow;

use crate::host::storage::Kept;
use crate::programs::agents::check;
use crate::programs::agents::download::{self, Download};
use crate::programs::binaries::{
    self, Binary, Candidate, Choice, Kind, Managed, Prefers, Runs, Source,
};

/// The variable that names Apalache's jar, where it is not the one Quint
/// fetched.
pub(crate) const JAR: &str = "COX_APALACHE_JAR";

/// The variable that names where Quint keeps what it fetches, in place
/// of `.quint` in the human's own folder.
const QUINT_HOME: &str = "QUINT_HOME";

/// What fetches Quint as it runs, where the human has none.
pub(crate) const NPX: &str = "npx";

/// What `npx` is told before Quint's own arguments: the Quint it fetches.
pub(crate) const QUINT_OF_NPM: &[&str] = &["-y", "@informalsystems/quint@0.35.0"];

/// The folders, from the system's own, programs are looked for in after
/// `PATH`: Cox started from the Dock has none of the shell's.
const BESIDE_PATH: [&str; 4] = [
    "opt/homebrew/bin",
    "usr/local/bin",
    "home/linuxbrew/.linuxbrew/bin",
    "usr/bin",
];

/// The folders, from the human's own, their installs put programs in.
const OWN: [&str; 3] = [".local/bin", ".cargo/bin", "go/bin"];

/// Where a Mac or a Linux machine keeps its JDKs, whether the `PATH`
/// leads there or not: whether the folder is from the human's own, the
/// folder, what the name of a JDK in it starts with, and where `java` is
/// in a JDK.
const JDKS: [(bool, &str, &str, &str); 7] = [
    (false, "opt/homebrew/opt", "openjdk", "bin/java"),
    (false, "usr/local/opt", "openjdk", "bin/java"),
    (
        false,
        "Library/Java/JavaVirtualMachines",
        "",
        "Contents/Home/bin/java",
    ),
    (
        true,
        "Library/Java/JavaVirtualMachines",
        "",
        "Contents/Home/bin/java",
    ),
    (true, ".local/share/mise/installs/java", "", "bin/java"),
    (true, ".sdkman/candidates/java", "", "bin/java"),
    (false, "usr/lib/jvm", "", "bin/java"),
];

/// A Mac's own `java`, from the system's folders: a stub that runs the
/// Java the Mac has, and with none only says that it found no Java
/// Runtime.
const SYSTEM_JAVA: &str = "usr/bin/java";

/// What a Mac asks where its Java is, from the system's folders: it
/// fails when the Mac has none.
const JAVA_HOME_OF_MAC: &str = "usr/libexec/java_home";

/// How long a Mac may take to say where its Java is.
const SAYS_ITS_JAVA_WITHIN: Duration = Duration::from_secs(3);

/// What the folder of an Apalache that Quint fetched is named before its
/// version.
const APALACHE: &str = "apalache-dist-";

/// Where Apalache's jar is in such a folder.
const JAR_WITHIN: &str = "apalache/lib/apalache.jar";

/// A tool Cox runs.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Tool {
    /// Reads the entities of a repository's `.ael/`.
    Ael,
    /// Reads what Cox inserts beside them.
    Kcl,
    /// Tries a contract's model.
    Quint,
    /// Apalache's jar, which has TLC, the search of every state, in it.
    Apalache,
    /// Runs TLC.
    Java,
}

/// What holds of a tool.
struct Spec {
    /// What it is called, and its choice kept by.
    name: &'static str,
    /// What Cox runs it for, as the settings screen says it.
    purpose: &'static str,
    variable: Option<(&'static str, Names)>,
    found: Found,
    fetched: Fetched,
    version: Version,
}

/// What a tool's environment variable names.
#[derive(Clone, Copy)]
enum Names {
    /// The tool itself, by its path, taken as it is.
    File,
    /// A JDK, whose `bin/java` is the tool where it is a file.
    Jdk,
}

/// Where a tool is looked for.
#[derive(Clone, Copy)]
enum Found {
    /// A program of this name on the `PATH`, then where Homebrew and the
    /// human's own installs put programs.
    Program(&'static str),
    /// A program of this name on the `PATH` alone.
    OnPath(&'static str),
    /// The jars of the Apalaches Quint fetched, the newest first.
    Jars,
    /// `java` on the `PATH`, then in the JDKs of this machine. A Mac's
    /// own `java` with no Java behind it is none (see [`Around::stub`]).
    Javas,
}

/// What gets a tool that is not on this machine.
#[derive(Clone, Copy)]
enum Fetched {
    /// Cox downloads this release of it.
    Pinned(&'static Pinned),
    /// This runner fetches it as it runs.
    Runner(&'static str),
    /// This program fetches it the first time it needs it: there is
    /// nothing to choose of it once one is here.
    Once(&'static str),
    Nothing,
}

/// How a tool's version is read.
#[derive(Clone, Copy)]
enum Version {
    /// It says it, to `--version`.
    Said,
    /// The folder it is kept in is named after it, as
    /// `apalache-dist-0.62.4`.
    Folder,
}

/// A release of a program that Cox downloads, checks by its SHA-256 and
/// keeps with the maps' indexers (see [`crate::programs::agents::download`]).
struct Pinned {
    name: &'static str,
    /// The environment variable that names the program to run instead.
    named_by: &'static str,
    version: &'static str,
    /// Where its releases are downloaded from, before the asset's name.
    releases: &'static str,
    /// The asset of each platform (see [`download::platform`]), with its
    /// SHA-256.
    assets: &'static [(&'static str, &'static str, &'static str)],
}

const AEL: Pinned = Pinned {
    name: "ael",
    named_by: "COX_AEL_BIN",
    version: "v0.3.0",
    releases: "https://github.com/0xff-ai/ael/releases/download/v0.3.0/",
    assets: &[
        (
            "darwin-aarch64",
            "ael-aarch64-apple-darwin.tar.gz",
            "28706e5ec4373fa09a58b8ffcd8683aee5a4ae2543779331ee842958372fa016",
        ),
        (
            "darwin-x86_64",
            "ael-x86_64-apple-darwin.tar.gz",
            "0ecb43e3bdb0d7b90b42e49e941dd3ab46d9cfb72e8fce1822fe172a442202cd",
        ),
        (
            "linux-x86_64",
            "ael-x86_64-unknown-linux-gnu.tar.gz",
            "77fb50379f891f3ae3923cd16dbd9d64b5da8dfcbc3b19fc58583ac9240c4b4c",
        ),
        (
            "linux-aarch64",
            "ael-aarch64-unknown-linux-gnu.tar.gz",
            "09456de5f2de2560cd496b8509034458077e1db5ab458e19edc652a643d38ecb",
        ),
    ],
};

const KCL: Pinned = Pinned {
    name: "kcl",
    named_by: "COX_KCL_BIN",
    version: "v0.13.3",
    releases: "https://github.com/kcl-lang/cli/releases/download/v0.13.3/",
    assets: &[
        (
            "darwin-aarch64",
            "kcl-v0.13.3-darwin-arm64.tar.gz",
            "df663e05e53d09373d6cd34fe198626565804b4c9001e0da4b7c1e55a3506d77",
        ),
        (
            "darwin-x86_64",
            "kcl-v0.13.3-darwin-amd64.tar.gz",
            "619e07eae8647c31e7d4187eeeacc8d76b8c10a6c37ddbcfa7d0d618abee9f43",
        ),
        (
            "linux-x86_64",
            "kcl-v0.13.3-linux-amd64.tar.gz",
            "37c8bf8e965f3f04f512a46fdb1ba471174d7d4592a831123115bcedb77d2633",
        ),
        (
            "linux-aarch64",
            "kcl-v0.13.3-linux-arm64.tar.gz",
            "f9275285bfe7fb8e6911a7459dd4a81305ff176fac68455431c10de50aff36ff",
        ),
    ],
};

impl Pinned {
    /// Where the release is downloaded from for `platform`.
    fn download(&self, platform: &str) -> Result<Download, String> {
        let asset = self.assets.iter().find(|(of, ..)| *of == platform);
        let (_, asset, sha256) = asset.ok_or_else(|| {
            format!(
                "`{}` is not on Cox's PATH, and Cox downloads none for {platform}: install it, \
                 or name it in {}",
                self.name, self.named_by
            )
        })?;
        Ok(Download {
            version: self.version.to_owned(),
            archive: format!("{}{asset}", self.releases),
            sha256: (*sha256).to_owned(),
        })
    }

    /// The program of the release, where Cox keeps it, if it is there.
    fn kept(&self) -> Option<PathBuf> {
        download::installed_at(Kept::IndexerDownloads, self.name, self.version)
            .map(|folder| folder.join(self.name))
    }

    /// The program of the release, downloaded first if it is not kept
    /// yet, with `told` told how that goes.
    fn installed(&self, told: &dyn Fn(String)) -> Result<PathBuf, String> {
        if let Some(kept) = self.kept() {
            return Ok(kept);
        }
        let from = self.download(&download::platform())?;
        let folder = download::installed(Kept::IndexerDownloads, self.name, &from, told);
        let folder = folder.map_err(|error| {
            format!(
                "`{}` is not on Cox's PATH, and its download failed: {error:#}. Install it, or \
                 name it in {}",
                self.name, self.named_by
            )
        })?;
        Ok(folder.join(self.name))
    }
}

/// Where the tools are looked for: what of the machine around Cox says
/// where they are.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Around {
    /// The `PATH`.
    pub path: Option<OsString>,
    /// The human's own folder.
    pub home: Option<PathBuf>,
    /// The folder the system's own folders are in: `/`, but for a test.
    pub root: PathBuf,
    /// The environment variables that name a tool, or where one is kept,
    /// each by its name, those that are set.
    pub variables: HashMap<String, OsString>,
}

thread_local! {
    /// Where a test has the tools looked for, on its thread.
    static ON_THIS_THREAD: RefCell<Option<Around>> = const { RefCell::new(None) };
}

/// Has the tools looked for in `around` on this thread from now on, in
/// place of this machine as Cox's environment says it, or there again for
/// `None`: a test's, which looks in folders of its own.
pub fn look_on_this_thread(around: Option<Around>) {
    ON_THIS_THREAD.with(|kept| *kept.borrow_mut() = around);
}

impl Around {
    /// This machine, as Cox's environment says it.
    #[must_use]
    pub fn here() -> Self {
        if let Some(around) = ON_THIS_THREAD.with(|kept| kept.borrow().clone()) {
            return around;
        }
        let named = Tool::ALL.into_iter().filter_map(Tool::variable);
        let variables = named
            .chain([QUINT_HOME, crate::reading::translate::engines::HF_HOME])
            .filter_map(|name| Some((name.to_owned(), std::env::var_os(name)?)))
            .collect();
        Self {
            path: std::env::var_os("PATH"),
            home: std::env::var_os("HOME").map(PathBuf::from),
            root: PathBuf::from("/"),
            variables,
        }
    }

    /// What the variable `name` is set to, unless to nothing.
    pub(crate) fn variable(&self, name: &str) -> Option<&OsStr> {
        let value = self.variables.get(name)?;
        (!value.is_empty()).then_some(value.as_os_str())
    }

    /// The folders of the `PATH`, in its order. One that is not absolute
    /// is left out, since it would be read from wherever Cox runs.
    fn on_path(&self) -> Vec<PathBuf> {
        let path = self.path.as_deref().unwrap_or_default();
        std::env::split_paths(path)
            .filter(|folder| folder.is_absolute())
            .collect()
    }

    /// The folders of the `PATH` with those programs are looked for in
    /// after it, the human's own among them.
    pub(crate) fn searched(&self) -> Vec<PathBuf> {
        let mut folders = self.on_path();
        folders.extend(BESIDE_PATH.iter().map(|beside| self.root.join(beside)));
        let home = self.home.iter();
        folders.extend(home.flat_map(|home| OWN.map(|own| home.join(own))));
        folders
    }

    /// The `java` of every JDK this machine keeps where JDKs are kept,
    /// those of a folder by their names.
    fn jdks(&self) -> Vec<PathBuf> {
        let mut javas = Vec::new();
        for (own, folder, starts, java) in JDKS {
            let folder = if own {
                self.home.as_ref().map(|home| home.join(folder))
            } else {
                Some(self.root.join(folder))
            };
            let mut kept = folder.map_or_default(|folder| entries(&folder, starts));
            kept.sort();
            javas.extend(kept.into_iter().map(|jdk| jdk.join(java)));
        }
        javas
    }

    /// The system's own `java`, when it is the stub of a Mac that has no
    /// Java behind it: the Mac's `java_home` is there, and does not
    /// answer a Java in time. Where there is no `java_home`, as off a
    /// Mac, the system's `java` is a Java like any other. It runs
    /// `java_home`, so it is not for where the window draws.
    fn stub(&self) -> Option<PathBuf> {
        let asked = self.root.join(JAVA_HOME_OF_MAC);
        if !asked.is_file() {
            return None;
        }
        let answer = crate::programs::process::run_with_deadline(
            &mut Command::new(asked),
            None,
            SAYS_ITS_JAVA_WITHIN,
            |_| {},
        );
        let has_java = answer.is_ok_and(|answer| answer.success());
        (!has_java).then(|| self.root.join(SYSTEM_JAVA))
    }

    /// The jar of every Apalache that Quint fetched, the newest first.
    fn jars(&self) -> Vec<PathBuf> {
        let home = self.variables.get(QUINT_HOME).map(PathBuf::from);
        let home = home.or_else(|| Some(self.home.as_ref()?.join(".quint")));
        let mut jars: Vec<PathBuf> = home
            .map_or_default(|home| entries(&home, APALACHE))
            .into_iter()
            .map(|fetched| fetched.join(JAR_WITHIN))
            .filter(|jar| jar.is_file())
            .collect();
        jars.sort();
        jars.reverse();
        jars
    }
}

/// What `folder` holds whose name starts with `starts`.
fn entries(folder: &Path, starts: &str) -> Vec<PathBuf> {
    let Ok(entries) = std::fs::read_dir(folder) else {
        return Vec::new();
    };
    entries
        .flatten()
        .filter(|entry| entry.file_name().to_string_lossy().starts_with(starts))
        .map(|entry| entry.path())
        .collect()
}

impl Tool {
    /// Every tool, in the order the settings screen lists them.
    pub const ALL: [Self; 5] = [
        Self::Ael,
        Self::Kcl,
        Self::Quint,
        Self::Apalache,
        Self::Java,
    ];

    /// What holds of it.
    const fn spec(self) -> Spec {
        match self {
            Self::Ael => Spec {
                name: AEL.name,
                purpose: "Map",
                variable: Some((AEL.named_by, Names::File)),
                found: Found::Program(AEL.name),
                fetched: Fetched::Pinned(&AEL),
                version: Version::Said,
            },
            Self::Kcl => Spec {
                name: KCL.name,
                purpose: "Map",
                variable: Some((KCL.named_by, Names::File)),
                found: Found::Program(KCL.name),
                fetched: Fetched::Pinned(&KCL),
                version: Version::Said,
            },
            Self::Quint => Spec {
                name: "quint",
                purpose: "Contracts",
                variable: None,
                found: Found::OnPath("quint"),
                fetched: Fetched::Runner(NPX),
                version: Version::Said,
            },
            Self::Apalache => Spec {
                name: "apalache.jar",
                purpose: "Contracts",
                variable: Some((JAR, Names::File)),
                found: Found::Jars,
                fetched: Fetched::Once("quint"),
                version: Version::Folder,
            },
            Self::Java => Spec {
                name: "java",
                purpose: "Contracts · runs Apalache",
                variable: Some(("JAVA_HOME", Names::Jdk)),
                found: Found::Javas,
                fetched: Fetched::Nothing,
                version: Version::Said,
            },
        }
    }

    /// What it is called, which its choice is kept by.
    #[must_use]
    pub const fn name(self) -> &'static str {
        self.spec().name
    }

    /// What Cox runs it for.
    #[must_use]
    pub const fn purpose(self) -> &'static str {
        self.spec().purpose
    }

    /// The environment variable that names it, if one does.
    #[must_use]
    pub fn variable(self) -> Option<&'static str> {
        self.spec().variable.map(|(name, _)| name)
    }

    /// The tool called `name`.
    #[must_use]
    pub fn named(name: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|tool| tool.name() == name)
    }

    /// Whether it is a program, which runs, and not a file one reads.
    #[must_use]
    pub const fn is_program(self) -> bool {
        !matches!(self.spec().found, Found::Jars)
    }

    /// Whether `path` is one of it to choose: a file, which someone may
    /// run when the tool is a program.
    #[must_use]
    pub fn takes(self, path: &Path) -> bool {
        if self.is_program() {
            check::runs(path)
        } else {
            path.is_file()
        }
    }

    /// What its variable names in `around`, with the variable, when it
    /// names one.
    fn named_in(self, around: &Around) -> Option<(&'static str, PathBuf)> {
        let (variable, means) = self.spec().variable?;
        let said = PathBuf::from(around.variable(variable)?);
        match means {
            Names::File => Some((variable, said)),
            Names::Jdk => {
                let java = said.join("bin/java");
                java.is_file().then_some((variable, java))
            }
        }
    }

    /// Every one of it found in `around`, in the order it is looked for,
    /// each file once, with where it is from. On a Mac it runs
    /// `java_home` for `java` (see [`Around::stub`]), so it is not for
    /// where the window draws.
    fn found_in(self, around: &Around) -> Vec<(Source, PathBuf)> {
        let named = |name: &str, folders: Vec<PathBuf>| {
            binaries::each_once(folders.into_iter().map(|folder| folder.join(name)))
        };
        let sourced = |files: Vec<PathBuf>| {
            let sourced = files.into_iter().map(|file| (Source::of(&file), file));
            sourced.collect::<Vec<_>>()
        };
        match self.spec().found {
            Found::Program(name) => sourced(named(name, around.searched())),
            Found::OnPath(name) => sourced(named(name, around.on_path())),
            Found::Jars => (around.jars().into_iter())
                .map(|jar| (Source::Other("quint"), jar))
                .collect(),
            Found::Javas => {
                let stub = around.stub();
                let on_path = around
                    .on_path()
                    .into_iter()
                    .map(|folder| folder.join("java"))
                    .filter(|java| stub.as_ref() != Some(java));
                let kept = around.jdks();
                binaries::each_once(on_path.chain(kept.clone()))
                    .into_iter()
                    .map(|file| {
                        let source = match Source::of(&file) {
                            Source::Path if kept.contains(&file) => Source::Other("JDK"),
                            source => source,
                        };
                        (source, file)
                    })
                    .collect()
            }
        }
    }

    /// What gets it when it is not here, `here` saying whether one is.
    fn managed(self, here: bool) -> Managed {
        match self.spec().fetched {
            Fetched::Pinned(pinned) => match pinned.download(&download::platform()) {
                Ok(_) => Managed::Download {
                    version: pinned.version.to_owned(),
                    installed: pinned.kept(),
                },
                Err(_) => Managed::None,
            },
            Fetched::Runner(runner) => Managed::Runner(runner.to_owned()),
            Fetched::Once(fetches) if !here => Managed::Runner(fetches.to_owned()),
            Fetched::Once(_) | Fetched::Nothing => Managed::None,
        }
    }

    /// Every one of it found in `around`, what gets it when none is, and
    /// which runs: the one its variable names, first among them and there
    /// once, whatever was chosen, or else what `choice` names while it is there, or else
    /// the first found, or else what gets it. A file the human chose that
    /// is found nowhere is among them too.
    #[must_use]
    pub fn binary(self, around: &Around, choice: Option<&Choice>) -> Binary {
        let named = self.named_in(around);
        let file = named
            .as_ref()
            .and_then(|(_, named)| named.canonicalize().ok());
        let is_named = |path: &Path| {
            let same = file.is_some() && path.canonicalize().ok() == file;
            same || named.as_ref().is_some_and(|(_, named)| named == path)
        };
        let mut found = self.found_in(around);
        found.retain(|(_, path)| !is_named(path));
        if let Some(Choice::At(chosen)) = choice
            && !is_named(chosen)
            && found.iter().all(|(_, path)| path != chosen)
            && self.takes(chosen)
        {
            found.push((Source::Other("Chosen"), chosen.clone()));
        }
        let managed = self.managed(named.is_some() || !found.is_empty());
        let paths: Vec<&Path> = found.iter().map(|(_, path)| path.as_path()).collect();
        let mut runs = binaries::resolve(&paths, &managed, choice, Prefers::Path);
        let mut candidates: Vec<Candidate> = found
            .into_iter()
            .map(|(source, path)| Candidate {
                source,
                path,
                version: None,
            })
            .collect();
        if let Some((variable, path)) = named {
            candidates.insert(
                0,
                Candidate {
                    source: Source::Variable(variable),
                    path,
                    version: None,
                },
            );
            runs = Runs::At(0);
        }
        Binary {
            candidates,
            managed,
            runs,
        }
    }

    /// [`Tool::binary`] on this machine, with what the human chose.
    #[must_use]
    pub fn here(self) -> Binary {
        let choice = binaries::chosen(Kind::Tool, self.name());
        self.binary(&Around::here(), choice.as_ref())
    }

    /// The version of the one at `path`. A program is run to say it, so
    /// it is not for where the window draws.
    #[must_use]
    pub fn version(self, path: &Path) -> Option<String> {
        match self.spec().version {
            Version::Said => binaries::version(path),
            Version::Folder => path
                .iter()
                .filter_map(OsStr::to_str)
                .find_map(|part| part.strip_prefix(APALACHE))
                .map(str::to_owned),
        }
    }

    /// `binary`, its own, with the version of each one found (see
    /// [`Tool::version`]).
    #[must_use]
    pub fn versioned(self, binary: Binary) -> Binary {
        binary.versioned_by(|path| self.version(path))
    }

    /// Downloads the release Cox manages of it now, unless it is kept
    /// already, telling `told` how that goes, in place of the first time
    /// it is needed. It blocks until the program is there, so it runs on
    /// a thread of its own.
    ///
    /// # Errors
    ///
    /// When Cox downloads none of it for this platform, or the download
    /// fails.
    pub fn install(self, told: &dyn Fn(String)) -> anyhow::Result<()> {
        let Fetched::Pinned(pinned) = self.spec().fetched else {
            anyhow::bail!("Cox downloads no {}", self.name());
        };
        pinned.installed(told).map(drop).map_err(|why| anyhow!(why))
    }

    /// The program that runs of it on this machine: the one found that
    /// runs (see [`Tool::binary`]), or the release Cox manages,
    /// downloaded first if it is not kept yet.
    ///
    /// # Errors
    ///
    /// Why it is not there and could not be downloaded.
    pub(crate) fn program(self) -> Result<PathBuf, String> {
        let binary = self.here();
        if let Some(found) = binary.running() {
            return Ok(found.path.clone());
        }
        let Fetched::Pinned(pinned) = self.spec().fetched else {
            return Err(format!("`{}` is not on Cox's PATH", self.name()));
        };
        let name = self.name();
        pinned.installed(&|note| tracing::info!(program = name, "{note}"))
    }
}

/// A way to start Quint: its program, and what it is told before Quint's
/// own arguments.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Start {
    pub program: String,
    pub before: &'static [&'static str],
}

/// The ways to start Quint on this machine, the one to try first before
/// the other: the `quint` that runs (see [`Tool::binary`]) before the one
/// `npx` fetches, or after it when that one was chosen.
pub(crate) fn quints() -> Vec<Start> {
    quints_of(&Tool::Quint.here())
}

/// [`quints`], with `binary` as what there is of Quint.
fn quints_of(binary: &Binary) -> Vec<Start> {
    let fetched = Start {
        program: NPX.to_owned(),
        before: QUINT_OF_NPM,
    };
    let found = |found: &Candidate| Start {
        program: found.path.to_string_lossy().into_owned(),
        before: &[],
    };
    match binary.running() {
        Some(runs) => vec![found(runs), fetched],
        None => std::iter::once(fetched)
            .chain(binary.candidates.first().map(found))
            .collect(),
    }
}

/// The `java` that runs on this machine (see [`Tool::binary`]), or, with
/// none found, `java` by its name alone.
pub(crate) fn java() -> PathBuf {
    let binary = Tool::Java.here();
    binary
        .running()
        .map_or_else(|| PathBuf::from("java"), |found| found.path.clone())
}

/// Apalache's jar on this machine: the one [`JAR`] names, the one the
/// human chose, or the newest Quint fetched (see [`Tool::binary`]).
///
/// # Errors
///
/// When [`JAR`] names no file, or no jar is here.
pub(crate) fn jar() -> Result<PathBuf, String> {
    jar_of(&Tool::Apalache.here())
}

/// [`jar`], with `binary` as what there is of the jar.
fn jar_of(binary: &Binary) -> Result<PathBuf, String> {
    match binary.running() {
        Some(found) if found.path.is_file() => Ok(found.path.clone()),
        Some(found) => Err(format!(
            "{JAR} is {}, which is no file",
            found.path.display()
        )),
        None => Err(format!(
            "it needs Apalache's jar, which has TLC: Quint fetches it into ~/.quint the first \
             time, or name one in {JAR}"
        )),
    }
}

#[cfg(test)]
mod tests {
    use std::os::unix::fs::PermissionsExt as _;

    use super::*;
    use crate::testing::TempDir;

    /// Writes a program at `file`, making the folders it is in.
    fn program(file: &Path) {
        std::fs::create_dir_all(file.parent().unwrap()).unwrap();
        std::fs::write(file, "#!/bin/sh\necho 'tool 1.2.3'\n").unwrap();
        std::fs::set_permissions(file, std::fs::Permissions::from_mode(0o755)).unwrap();
    }

    /// A machine in `scratch`: its system's folders in `root`, the
    /// human's own in `home`, and `bin`, then `more`, on its `PATH`.
    fn machine(scratch: &TempDir) -> Around {
        let path = std::env::join_paths([scratch.join("bin"), scratch.join("more")]).unwrap();
        Around {
            path: Some(path),
            home: Some(scratch.join("home")),
            root: scratch.join("root"),
            variables: HashMap::new(),
        }
    }

    /// `around`, with the variable `name` set to `value`.
    fn with(mut around: Around, name: &str, value: &Path) -> Around {
        around.variables.insert(name.to_owned(), value.into());
        around
    }

    /// The paths of what was found, in their order.
    fn paths(binary: &Binary) -> Vec<&Path> {
        let found = binary.candidates.iter();
        found.map(|found| found.path.as_path()).collect()
    }

    fn at(path: &Path) -> Choice {
        Choice::At(path.to_owned())
    }

    #[test]
    fn the_settings_screen_lists_the_tools_by_what_each_is_for() {
        let listed = Tool::ALL.map(|tool| (tool.name(), tool.purpose(), tool.variable()));
        assert_eq!(
            listed,
            [
                ("ael", "Map", Some("COX_AEL_BIN")),
                ("kcl", "Map", Some("COX_KCL_BIN")),
                ("quint", "Contracts", None),
                ("apalache.jar", "Contracts", Some("COX_APALACHE_JAR")),
                ("java", "Contracts · runs Apalache", Some("JAVA_HOME")),
            ]
        );
        for tool in Tool::ALL {
            assert_eq!(Tool::named(tool.name()), Some(tool));
        }
        assert_eq!(Tool::named("tlc"), None);
        assert!(!Tool::Apalache.is_program());
    }

    #[test]
    fn a_release_is_pinned_for_each_platform_cox_runs_on() {
        for pinned in [&AEL, &KCL] {
            for platform in [
                "darwin-aarch64",
                "darwin-x86_64",
                "linux-x86_64",
                "linux-aarch64",
            ] {
                let from = pinned.download(platform).unwrap();
                assert_eq!(from.version, pinned.version);
                assert!(
                    from.archive.starts_with(pinned.releases),
                    "{}",
                    from.archive
                );
                assert!(from.archive.contains(pinned.version), "{}", from.archive);
                assert_eq!(from.sha256.len(), 64);
            }
            let why = pinned.download("windows-x86_64").unwrap_err();
            assert!(why.contains(pinned.named_by), "{why}");
        }
    }

    #[test]
    fn programs_are_looked_for_beside_path_and_in_the_humans_own_folders() {
        let around = Around {
            path: Some("/a:/b:relative".into()),
            home: Some(PathBuf::from("/home/h")),
            root: PathBuf::from("/"),
            variables: HashMap::new(),
        };
        let folders = around.searched();
        assert_eq!(folders[..2], [PathBuf::from("/a"), PathBuf::from("/b")]);
        assert!(folders.contains(&PathBuf::from("/opt/homebrew/bin")));
        assert!(folders.contains(&PathBuf::from("/home/h/.local/bin")));
        assert!(!folders.contains(&PathBuf::from("relative")));
    }

    #[test]
    fn with_no_choice_the_first_found_runs_or_else_what_cox_manages() {
        crate::testing::scratch::data();
        let scratch = TempDir::new();
        let around = machine(&scratch);
        let pinned = |installed| Managed::Download {
            version: AEL.version.to_owned(),
            installed,
        };

        // Nothing is here: the pinned release is to run, downloaded the
        // first time it is needed.
        let none = Tool::Ael.binary(&around, None);
        assert_eq!(paths(&none), Vec::<&Path>::new());
        assert_eq!(
            (none.managed.clone(), none.runs),
            (pinned(None), Runs::Managed)
        );

        // The PATH's first runs, before where Homebrew and the human's
        // own installs put programs.
        let found = [
            scratch.join("more/ael"),
            scratch.join("root/opt/homebrew/bin/ael"),
            scratch.join("home/.cargo/bin/ael"),
        ];
        for file in &found {
            program(file);
        }
        program(&scratch.join("bin/kcl"));
        let binary = Tool::Ael.binary(&around, None);
        assert_eq!(paths(&binary), found.each_ref().map(PathBuf::as_path));
        assert_eq!(binary.runs, Runs::At(0));
        assert_eq!(binary.candidates[1].source, Source::Homebrew);
        assert_eq!(binary.candidates[2].source, Source::Cargo);

        // Once Cox keeps the release, it is what Cox manages, and still
        // gives way to what is found.
        let kept = crate::host::storage::path(Kept::IndexerDownloads).unwrap();
        let kept = kept.join("ael").join(AEL.version);
        program(&kept.join("ael"));
        std::fs::write(kept.join(".cox-unpacked"), "").unwrap();
        let binary = Tool::Ael.binary(&around, None);
        assert_eq!(binary.managed, pinned(Some(kept.join("ael"))));
        assert_eq!(binary.runs, Runs::At(0));
    }

    #[test]
    fn what_was_chosen_runs_while_it_is_there() {
        crate::testing::scratch::data();
        let scratch = TempDir::new();
        let around = machine(&scratch);
        let (first, second) = (scratch.join("bin/kcl"), scratch.join("more/kcl"));
        program(&first);
        program(&second);

        let runs = |choice: Option<Choice>| Tool::Kcl.binary(&around, choice.as_ref()).runs;
        assert_eq!(runs(None), Runs::At(0));
        assert_eq!(runs(Some(at(&second))), Runs::At(1));
        assert_eq!(runs(Some(Choice::Managed)), Runs::Managed);

        // One chosen that is found nowhere is among them while it is a
        // program, and runs.
        let own = scratch.join("elsewhere/kcl");
        assert_eq!(runs(Some(at(&own))), Runs::At(0));
        program(&own);
        let binary = Tool::Kcl.binary(&around, Some(&at(&own)));
        assert_eq!(paths(&binary), [&*first, &*second, &*own]);
        assert_eq!(binary.candidates[2].source, Source::Other("Chosen"));
        assert_eq!(binary.runs, Runs::At(2));

        // Gone again, what runs with no choice does.
        std::fs::remove_file(&own).unwrap();
        assert_eq!(runs(Some(at(&own))), Runs::At(0));
        std::fs::write(&own, "no program").unwrap();
        assert_eq!(runs(Some(at(&own))), Runs::At(0));
    }

    #[test]
    fn the_variable_of_a_tool_wins_over_what_was_chosen() {
        crate::testing::scratch::data();
        let scratch = TempDir::new();
        let (first, second) = (scratch.join("bin/ael"), scratch.join("more/ael"));
        program(&first);
        program(&second);
        // Taken as it is, a program or not.
        let named = scratch.join("named/ael");
        let around = with(machine(&scratch), "COX_AEL_BIN", &named);

        for choice in [None, Some(at(&second)), Some(Choice::Managed)] {
            let binary = Tool::Ael.binary(&around, choice.as_ref());
            assert_eq!(paths(&binary), [&*named, &*first, &*second]);
            assert_eq!(binary.candidates[0].source, Source::Variable("COX_AEL_BIN"));
            assert_eq!(binary.named(), Some("COX_AEL_BIN"));
            assert_eq!(binary.running().map(|runs| &*runs.path), Some(&*named));
        }

        // One it names among those found is there once, as the variable's,
        // by whatever link it names it.
        let linked = scratch.join("linked");
        std::os::unix::fs::symlink(scratch.join("more"), &linked).unwrap();
        for named in [second.clone(), linked.join("ael")] {
            let around = with(machine(&scratch), "COX_AEL_BIN", &named);
            let binary = Tool::Ael.binary(&around, Some(&at(&first)));
            assert_eq!(paths(&binary), [&*named, &*first]);
            assert_eq!(binary.runs, Runs::At(0));
        }

        // Set to nothing, it names none.
        let around = with(machine(&scratch), "COX_AEL_BIN", Path::new(""));
        let binary = Tool::Ael.binary(&around, Some(&at(&second)));
        assert_eq!((binary.named(), binary.runs), (None, Runs::At(1)));
    }

    #[test]
    fn quint_starts_as_the_one_that_runs_before_the_other() {
        let scratch = TempDir::new();
        let around = machine(&scratch);
        let npx = Start {
            program: "npx".to_owned(),
            before: &["-y", "@informalsystems/quint@0.35.0"],
        };
        let own = |file: &Path| Start {
            program: file.to_str().unwrap().to_owned(),
            before: &[],
        };
        let starts = |choice: Option<Choice>| {
            let binary = Tool::Quint.binary(&around, choice.as_ref());
            assert_eq!(binary.managed, Managed::Runner("npx".to_owned()));
            quints_of(&binary)
        };

        // With none on the PATH, the one npm has.
        program(&scratch.join("home/.local/bin/quint"));
        assert_eq!(starts(None), std::slice::from_ref(&npx));

        // The human's own first, as before there was a choice.
        let (first, second) = (scratch.join("bin/quint"), scratch.join("more/quint"));
        program(&first);
        program(&second);
        assert_eq!(starts(None), [own(&first), npx.clone()]);
        assert_eq!(starts(Some(at(&second))), [own(&second), npx.clone()]);
        assert_eq!(starts(Some(Choice::Managed)), [npx.clone(), own(&first)]);
        assert_eq!(starts(Some(at(&scratch.join("gone")))), [own(&first), npx]);
    }

    #[test]
    fn the_jar_is_the_newest_quint_fetched_unless_another_is_named_or_chosen() {
        let scratch = TempDir::new();
        let around = machine(&scratch);
        let fetched = |home: &Path, version: &str| {
            let jar = home
                .join(format!("apalache-dist-{version}"))
                .join(JAR_WITHIN);
            std::fs::create_dir_all(jar.parent().unwrap()).unwrap();
            std::fs::write(&jar, "").unwrap();
            jar
        };
        let jar = |around: &Around, choice: Option<Choice>| {
            let binary = Tool::Apalache.binary(around, choice.as_ref());
            (jar_of(&binary), binary)
        };

        // None is here yet: Quint fetches it, and nothing is to install.
        let (found, binary) = jar(&around, None);
        assert!(
            found
                .unwrap_err()
                .contains("Quint fetches it into ~/.quint")
        );
        assert_eq!(binary.managed, Managed::Runner("quint".to_owned()));
        assert_eq!(binary.runs, Runs::Managed);

        let quint = scratch.join("home/.quint");
        let (older, newer) = (fetched(&quint, "0.47.2"), fetched(&quint, "0.62.4"));
        std::fs::create_dir_all(quint.join("apalache-dist-0.99.0")).unwrap();
        let (found, binary) = jar(&around, None);
        assert_eq!(found, Ok(newer.clone()));
        assert_eq!(paths(&binary), [&*newer, &*older]);
        assert_eq!(binary.managed, Managed::None);
        assert_eq!(binary.candidates[0].source, Source::Other("quint"));
        assert_eq!(jar(&around, Some(at(&older))).0, Ok(older.clone()));
        assert_eq!(jar(&around, Some(Choice::Managed)).0, Ok(newer.clone()));

        // Its version is its folder's: a jar is not run to say it.
        let versioned = Tool::Apalache.versioned(binary);
        let versions = versioned
            .candidates
            .iter()
            .map(|jar| jar.version.as_deref());
        assert_eq!(
            versions.collect::<Vec<_>>(),
            [Some("0.62.4"), Some("0.47.2")]
        );
        assert_eq!(Tool::Apalache.version(&scratch.join("apalache.jar")), None);

        // Where Quint keeps what it fetches is where QUINT_HOME says.
        let moved = with(around.clone(), "QUINT_HOME", &scratch.join("quint"));
        assert!(jar(&moved, None).0.is_err());
        let there = fetched(&scratch.join("quint"), "0.50.0");
        assert_eq!(jar(&moved, None).0, Ok(there));

        // The variable's wins, and one that is no file is told so.
        let named = scratch.join("named.jar");
        let named_around = with(around, JAR, &named);
        let (found, binary) = jar(&named_around, Some(at(&older)));
        assert_eq!(
            found,
            Err(format!("{JAR} is {}, which is no file", named.display()))
        );
        assert_eq!(binary.named(), Some(JAR));
        std::fs::write(&named, "").unwrap();
        assert_eq!(jar(&named_around, Some(at(&older))).0, Ok(named));
    }

    #[test]
    fn java_is_found_on_the_path_and_in_the_jdks_of_the_machine() {
        let scratch = TempDir::new();
        let around = machine(&scratch);
        let none = Tool::Java.binary(&around, None);
        assert_eq!(
            (none.managed.clone(), none.runs),
            (Managed::None, Runs::Nothing)
        );

        let jdks = "Library/Java/JavaVirtualMachines";
        let found = [
            scratch.join("bin/java"),
            scratch.join("root/opt/homebrew/opt/openjdk@21/bin/java"),
            scratch
                .join("root")
                .join(jdks)
                .join("temurin-21.jdk/Contents/Home/bin/java"),
            scratch
                .join("home")
                .join(jdks)
                .join("zulu-17.jdk/Contents/Home/bin/java"),
            scratch.join("home/.local/share/mise/installs/java/25.0.1/bin/java"),
            scratch.join("home/.sdkman/candidates/java/21.0.5-tem/bin/java"),
            scratch.join("root/usr/lib/jvm/java-21-openjdk/bin/java"),
        ];
        for file in &found {
            program(file);
        }
        // What is no JDK of Homebrew's is not looked in.
        program(&scratch.join("root/opt/homebrew/opt/node/bin/java"));
        // One the PATH leads to as well is there once.
        let linked = scratch.join("more/java");
        std::fs::create_dir_all(linked.parent().unwrap()).unwrap();
        std::os::unix::fs::symlink(&found[4], &linked).unwrap();

        let binary = Tool::Java.binary(&around, None);
        let mut expected: Vec<&Path> = found.iter().map(PathBuf::as_path).collect();
        expected.remove(4);
        expected.insert(1, &linked);
        assert_eq!(paths(&binary), expected);
        assert_eq!(binary.runs, Runs::At(0));
        let sources: Vec<String> = (binary.candidates.iter())
            .map(|found| found.source.to_string())
            .collect();
        assert_eq!(
            sources,
            ["PATH", "PATH", "Homebrew", "JDK", "JDK", "JDK", "JDK"]
        );
        let chosen = Tool::Java.binary(&around, Some(&at(&found[6])));
        assert_eq!(chosen.running().map(|runs| &*runs.path), Some(&*found[6]));

        // JAVA_HOME names a JDK, whose java wins while it is a file.
        let home = scratch.join("jdk");
        let named = with(around, "JAVA_HOME", &home);
        let binary = Tool::Java.binary(&named, Some(&at(&found[6])));
        assert_eq!((binary.named(), binary.runs), (None, Runs::At(6)));
        program(&home.join("bin/java"));
        let binary = Tool::Java.binary(&named, Some(&at(&found[6])));
        assert_eq!(binary.named(), Some("JAVA_HOME"));
        assert_eq!(
            binary.running().map(|runs| runs.path.clone()),
            Some(home.join("bin/java"))
        );
    }

    #[test]
    fn a_macs_own_java_is_one_only_with_a_java_behind_it() {
        crate::testing::scratch::data();
        let scratch = TempDir::new();
        let system = scratch.join("root/usr/bin");
        let around = Around {
            path: Some(system.clone().into()),
            ..machine(&scratch)
        };
        let java = system.join("java");
        program(&java);
        let listed = || {
            let binary = Tool::Java.binary(&around, None);
            let found = binary.candidates.into_iter();
            (
                found.map(|found| found.path).collect::<Vec<_>>(),
                binary.runs,
            )
        };
        let asked = scratch.join("root/usr/libexec/java_home");
        let answers = |exit: u8| {
            program(&asked);
            std::fs::write(&asked, format!("#!/bin/sh\nexit {exit}\n")).unwrap();
        };

        // Off a Mac there is no `java_home`: the system's java is a Java.
        assert_eq!(listed(), (vec![java.clone()], Runs::At(0)));

        // A Mac with no Java has only the stub, which is none: nothing
        // is found, and what runs TLC falls back to the bare name.
        answers(1);
        assert_eq!(listed(), (Vec::new(), Runs::Nothing));
        look_on_this_thread(Some(around.clone()));
        assert_eq!(super::java(), PathBuf::from("java"));

        // A JDK elsewhere is still found beside the stub.
        let jdk = scratch.join("root/opt/homebrew/opt/openjdk/bin/java");
        program(&jdk);
        assert_eq!(listed(), (vec![jdk.clone()], Runs::At(0)));

        // With a Java behind it, the Mac's own java is listed as before.
        answers(0);
        assert_eq!(listed(), (vec![java.clone(), jdk], Runs::At(0)));
        assert_eq!(super::java(), java);
        look_on_this_thread(None);
    }

    #[test]
    fn a_program_says_its_version() {
        crate::testing::scratch::data();
        let scratch = TempDir::new();
        let tool = scratch.join("bin/kcl");
        program(&tool);
        let binary = Tool::Kcl.versioned(Tool::Kcl.binary(&machine(&scratch), None));
        assert_eq!(binary.candidates[0].version.as_deref(), Some("1.2.3"));
    }

    #[test]
    fn a_test_has_the_tools_looked_for_in_folders_of_its_own() {
        crate::testing::scratch::data();
        let scratch = TempDir::new();
        program(&scratch.join("bin/java"));
        look_on_this_thread(Some(machine(&scratch)));
        assert_eq!(Around::here(), machine(&scratch));
        assert_eq!(java(), scratch.join("bin/java"));
        std::fs::remove_file(scratch.join("bin/java")).unwrap();
        assert_eq!(java(), PathBuf::from("java"));
        look_on_this_thread(None);
        assert_eq!(Around::here().root, PathBuf::from("/"));
    }
}
