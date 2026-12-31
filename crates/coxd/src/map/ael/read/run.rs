//! Reading an AEL repository with `ael` and `kcl`, once for each state
//! of `.ael/` and `.cox/`: a page that asks every few seconds is told
//! what was read last until a file there changes.
//!
//! `kcl` writes a lock beside the `kcl.mod` it runs with, so it runs in
//! a folder of links to what the folder holds, with a `kcl.mod` and a
//! collector of its own: nothing is written in the repository, and `ael
//! check` sees the same files before and after.
//!
//! `kcl` fetches a package from Git again on every run, so the packages
//! `.cox/` depends on are found once for each state of its module and
//! its lock, and `kcl` is given where they are from then on (see
//! [`resolved`]).

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::{Arc, Mutex, OnceLock, PoisonError};
use std::time::{Duration, Instant, UNIX_EPOCH};

use serde::Deserialize;
use sha2::{Digest as _, Sha256};

use super::Bundle;
use crate::map::ael::contract::{self, Declared};
use crate::map::ael::stand::{Root, Temporary};
use crate::map::ael::tools::Tools;
use crate::map::ael::workspace::{AEL, COX, GENERATED, MODULE, Workspace};

/// What `kcl` writes beside [`MODULE`].
const LOCK: &str = "kcl.mod.lock";
/// The folders a reading is of, each with the files, beside its `.k`
/// files, that count.
const STAMPED: [(&str, &[&str]); 2] = [(AEL, &[MODULE, "ael.pins"]), (COX, &[MODULE, LOCK])];
/// The collector's file, in the folder `kcl` runs in.
const COLLECTOR: &str = "_cox_collect.k";
/// The module `kcl` collects [`COX`] with: it depends on nothing, as
/// `kcl` is given where each package is.
const BARE: &str = "\
[package]
name = \"cox_collect\"
edition = \"v0.13.3\"
version = \"0.0.1\"
";
/// What `kcl` evaluates after the files of [`COX`], and, with the
/// schemas imported from [`AEL`]'s own, after the files of [`AEL`].
const COLLECT: &str = "\
import cox

cox_bundle = {
    c4_roles   = cox.C4Role.instances(True)
    boundaries = cox.BoundaryProfile.instances(True)
    contracts  = cox.QuintContract.instances(True)
    checks     = cox.QuintCheck.instances(True)
    held       = cox.Held.instances(True)
}
";
/// What [`COLLECT`] imports from in [`AEL`].
const COLLECT_FROM_AEL: &str = "import ext.cox";
/// How long each program has.
const WITHIN: Duration = Duration::from_mins(2);
/// How long a reading that failed stands before it is tried again, as
/// once a program was installed.
const TRIED_AGAIN_AFTER: Duration = Duration::from_secs(30);

/// An AEL repository as it was read last.
#[derive(Debug)]
pub(crate) struct Read {
    /// What stands for the state of `.ael/` it was read at.
    pub stamp: String,
    /// What was read, or why nothing was.
    pub bundle: Result<Bundle, Vec<String>>,
    at: Instant,
    /// Its contracts, written, once they were asked for.
    contracts: OnceLock<Vec<Declared>>,
}

impl Read {
    /// The contracts it declares, each written, or, with its id, why it
    /// is not; none of a repository that was not read.
    pub fn contracts(&self) -> &[Declared] {
        let written = || {
            self.bundle
                .as_ref()
                .map_or_else(|_| Vec::new(), contract::written)
        };
        self.contracts.get_or_init(written)
    }

    fn stands(&self, stamp: &str) -> bool {
        self.stamp == stamp && (self.bundle.is_ok() || self.at.elapsed() < TRIED_AGAIN_AFTER)
    }
}

impl Workspace {
    /// What stands for the state of its `.ael/` and its `.cox/`: their
    /// `.k` files, but those `ael` generates, with the module and the
    /// pins of the one and the module and the lock of the other, by
    /// their sizes and times, with none read; and where they are, so
    /// that a project that keeps them elsewhere from now on is told
    /// anew. The code is no part of it.
    pub fn stamp(&self) -> String {
        let mut sum = Sha256::new();
        sum.update(self.spec().as_os_str().as_encoded_bytes());
        for (folder, beside) in STAMPED {
            let mut files = Vec::new();
            stamped(&self.spec().join(folder), Path::new(""), beside, &mut files);
            files.sort();
            for (file, size, changed) in files {
                sum.update(format!("{folder}\0{}\0{size}\0{changed}\0", file.display()));
            }
        }
        let sum = format!("{:x}", sum.finalize());
        sum[..16].to_owned()
    }
}

/// The `.k` files below `below` of `top`, and those of `beside` in `top`
/// itself, each with its size and when it changed.
fn stamped(top: &Path, below: &Path, beside: &[&str], files: &mut Vec<(PathBuf, u64, u128)>) {
    let entries = std::fs::read_dir(top.join(below));
    for entry in entries.into_iter().flatten().flatten() {
        let name = entry.file_name();
        let path = below.join(&name);
        let Ok(stat) = entry.metadata() else {
            continue;
        };
        if stat.is_dir() {
            if name != GENERATED {
                stamped(top, &path, beside, files);
            }
            continue;
        }
        let counts = path.extension().is_some_and(|extension| extension == "k")
            || (below.as_os_str().is_empty() && beside.iter().any(|file| name == *file));
        if counts {
            let changed = stat.modified().ok();
            let changed = changed.and_then(|changed| changed.duration_since(UNIX_EPOCH).ok());
            files.push((
                path,
                stat.len(),
                changed.map_or(0, |changed| changed.as_nanos()),
            ));
        }
    }
}

/// The readings kept, each by what it is of.
static KEPT: Mutex<BTreeMap<Workspace, Arc<Read>>> = Mutex::new(BTreeMap::new());
/// Held, each while its specification is read, so that two that ask of
/// one at once run the programs once, and none waits for another's.
static READING: Mutex<BTreeMap<Workspace, Arc<Mutex<()>>>> = Mutex::new(BTreeMap::new());

fn kept(of: &Workspace, stamp: &str) -> Option<Arc<Read>> {
    let kept = KEPT.lock().unwrap_or_else(PoisonError::into_inner);
    kept.get(of).filter(|read| read.stands(stamp)).cloned()
}

impl Workspace {
    /// The specification, read: as it was read last, while its `.ael/`
    /// and its `.cox/` are as they were then.
    pub fn read(&self) -> Arc<Read> {
        let stamp = self.stamp();
        if let Some(read) = kept(self, &stamp) {
            return read;
        }
        let reading = {
            let mut reading = READING.lock().unwrap_or_else(PoisonError::into_inner);
            reading.entry(self.clone()).or_default().clone()
        };
        let _one = reading.lock().unwrap_or_else(PoisonError::into_inner);
        if let Some(read) = kept(self, &stamp) {
            return read;
        }
        let bundle = Tools::found(inserts(self.spec()).is_some())
            .map_err(|why| vec![why])
            .and_then(|tools| read_with(self, &tools));
        let read = Arc::new(Read {
            stamp,
            bundle,
            at: Instant::now(),
            contracts: OnceLock::new(),
        });
        let mut kept = KEPT.lock().unwrap_or_else(PoisonError::into_inner);
        kept.insert(self.clone(), read.clone());
        read
    }

    /// The contracts it declares, each by its name and its folder from
    /// [`Self::spec`]; none of one that is not AEL's, or does not read.
    pub fn homes(&self) -> Vec<(String, String)> {
        if !self.is_backed() {
            return Vec::new();
        }
        let read = self.read();
        let written = read.contracts().iter().filter_map(|one| one.as_ref().ok());
        written
            .map(|written| (written.id.clone(), written.folder.clone()))
            .collect()
    }
}

/// Reads `of` with `tools`, whatever was read before.
///
/// # Errors
///
/// Why a program did not run, or what it answered does not read.
pub(crate) fn read_with(of: &Workspace, tools: &Tools) -> Result<Bundle, Vec<String>> {
    let root = Root::of(of)
        .map_err(|error| vec![format!("no folder for `ael` to read was made: {error}")])?;
    let repository = root.path();
    // `ael` generates what the module of `.ael/` depends on, so it runs
    // before `kcl`.
    let inspected = ael(repository, tools, &["inspect", "--all", "--json"])?;
    let checked = ael(repository, tools, &["check", "--json"])?;
    let collected = match (&tools.kcl, inserts(repository)) {
        (Some(kcl), Some(inserts)) => Some(collected(repository, kcl, tools, inserts)?),
        _ => None,
    };
    let mut bundle = Bundle::of(&inspected, &checked, collected.as_deref())?;
    let module = std::fs::read_to_string(repository.join(AEL).join(MODULE));
    bundle.ignore = module.map_or_else(|_| Vec::new(), |module| ignored(&module));
    bundle.packaged = inserts(repository) == Some(Inserts::Package);
    Ok(bundle)
}

/// The globs `[ael] ignore` of `module`, the text of the module of
/// `.ael/`, says: none when it says none, or does not read.
pub(in crate::map::ael) fn ignored(module: &str) -> Vec<String> {
    #[derive(Deserialize)]
    struct Module {
        ael: Ael,
    }
    #[derive(Deserialize)]
    struct Ael {
        ignore: Vec<String>,
    }
    toml::from_str::<Module>(module).map_or_else(|_| Vec::new(), |module| module.ael.ignore)
}

/// Where a repository says what Cox inserts, which `kcl` alone reads.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Inserts {
    /// In [`COX`], a package of its own.
    Package,
    /// In [`AEL`], by the schemas it keeps there itself.
    Legacy,
}

/// Where `repository` says what Cox inserts, if it says any: in its
/// package when it has one, whatever its `.ael/` holds.
fn inserts(repository: &Path) -> Option<Inserts> {
    if repository.join(COX).join(MODULE).is_file() {
        return Some(Inserts::Package);
    }
    let schemas = repository.join(AEL).join(SCHEMAS).join("cox.k");
    schemas.is_file().then_some(Inserts::Legacy)
}

/// Where `kcl` keeps its own files, and Cox what it found with it.
fn home(tools: &Tools) -> PathBuf {
    let among_temporary = || std::env::temp_dir().join("cox-kcl-home");
    tools.kcl_home.clone().unwrap_or_else(among_temporary)
}

/// Where `kcl` is to keep its own files, for it and for `ael`.
fn at_home(command: &mut Command, tools: &Tools) {
    // Left to itself it keeps them in the human's own folder, and stops
    // where it may not write there.
    let home = home(tools);
    command.env("KCL_PKG_PATH", home.join("packages"));
    command.env("KCL_LIB_HOME", home.join("lib"));
}

/// What `ael` writes on its standard output, run in `repository` with
/// `arguments` and never with its daemon. It answers in JSON whether it
/// found something wrong or not, so how it ended is not looked at while
/// it wrote some.
fn ael(repository: &Path, tools: &Tools, arguments: &[&str]) -> Result<String, Vec<String>> {
    let mut command = Command::new(&tools.ael);
    command.arg("--no-daemon").arg("--root").arg(repository);
    command.args(arguments).current_dir(repository);
    command.env("AEL_NO_DAEMON", "1");
    at_home(&mut command, tools);
    let said = format!("ael {}", arguments.join(" "));
    wrote(&mut command, &said, |out| out)
}

/// The JSON object in what `kcl` wrote: `kcl` says what it fetches, as
/// `cloning '...'`, on the lines before it.
fn object(out: &str) -> &str {
    let mut from = 0;
    for line in out.split_inclusive('\n') {
        if line.starts_with('{') {
            return &out[from..];
        }
        from += line.len();
    }
    ""
}

/// The answer in what `command`, named `said` to the human, wrote on
/// its standard output, which `answer` finds there.
fn wrote(
    command: &mut Command,
    said: &str,
    answer: fn(&str) -> &str,
) -> Result<String, Vec<String>> {
    let output = crate::programs::process::run_with_deadline(command, None, WITHIN, |_| {})
        .map_err(|error| vec![format!("`{said}` did not start: {error}")])?;
    let out = String::from_utf8_lossy(&output.stdout);
    if output.status.is_none() {
        return Err(vec![format!(
            "`{said}` took longer than {} s and was stopped",
            WITHIN.as_secs()
        )]);
    }
    let out = answer(&out);
    if out.trim().is_empty() {
        let why = String::from_utf8_lossy(&output.stderr);
        let why: Vec<&str> = why.lines().filter(|line| !line.trim().is_empty()).collect();
        let last = why.len().saturating_sub(12);
        return Err(vec![format!(
            "`{said}` answered nothing: {}",
            why[last..].join("\n")
        )]);
    }
    Ok(out.to_owned())
}

/// A folder `kcl` runs in.
struct Mirror(Temporary);

impl Mirror {
    /// One that holds a link to each thing `folder` holds but its module
    /// and its lock, which `kcl` writes, and the module `module` and
    /// the collector `collect` if they are given.
    fn of(folder: &Path, module: Option<&str>, collect: Option<&str>) -> std::io::Result<Self> {
        let made = Temporary::new()?;
        for entry in std::fs::read_dir(folder)? {
            let entry = entry?;
            let name = entry.file_name();
            if name != MODULE && name != LOCK && name != COLLECTOR {
                std::os::unix::fs::symlink(entry.path(), made.path().join(&name))?;
            }
        }
        for (name, text) in [(MODULE, module), (COLLECTOR, collect)] {
            if let Some(text) = text {
                std::fs::write(made.path().join(name), text)?;
            }
        }
        Ok(Self(made))
    }

    /// Copies `name` of `folder` into it, if `folder` has it.
    fn copies(&self, folder: &Path, name: &str) -> std::io::Result<()> {
        match std::fs::copy(folder.join(name), self.0.path().join(name)) {
            Err(error) if error.kind() != std::io::ErrorKind::NotFound => Err(error),
            _ => Ok(()),
        }
    }
}

/// `made`, or why `kcl` has no folder to run in.
fn mirrored<T>(made: std::io::Result<T>) -> Result<T, Vec<String>> {
    made.map_err(|error| vec![format!("no folder for `kcl` to run in was made: {error}")])
}

/// The folder of [`AEL`] that holds the schemas, which the other files
/// import: `kcl` does not find a file given to it that another imports.
const SCHEMAS: &str = "ext";

/// The `.k` files below `top` that `kcl` is given, each by its path from
/// `top`, in order: all but those `ael` generates and, in [`AEL`], the
/// schemas.
fn sources(top: &Path, inserts: Inserts) -> Vec<PathBuf> {
    let mut files = Vec::new();
    stamped(top, Path::new(""), &[], &mut files);
    let sources = files.into_iter().map(|(file, ..)| file);
    let mut sources: Vec<PathBuf> = sources
        .filter(|file| inserts == Inserts::Package || !file.starts_with(SCHEMAS))
        .collect();
    sources.sort();
    sources
}

/// What `kcl mod metadata` answers.
#[derive(Deserialize)]
struct Metadata {
    #[serde(default)]
    packages: BTreeMap<String, Package>,
}

#[derive(Deserialize)]
struct Package {
    #[serde(default)]
    manifest_path: PathBuf,
}

/// The folder of each package the module of `cox` depends on, by the
/// package's name. `kcl` fetches them, once for each state of the module
/// and its lock: what it answered is kept by their hash, and stands
/// while each folder is there, so a later reading reaches for no network.
fn resolved(
    cox: &Path,
    kcl: &Path,
    tools: &Tools,
) -> Result<BTreeMap<String, PathBuf>, Vec<String>> {
    let mut sum = Sha256::new();
    for name in [MODULE, LOCK] {
        let text = std::fs::read(cox.join(name)).unwrap_or_default();
        sum.update(format!("{name}\0{}\0", text.len()));
        sum.update(text);
    }
    let kept = home(tools).join("resolved");
    let file = kept.join(format!("{:x}.json", sum.finalize()));
    let stands = |packages: &BTreeMap<String, PathBuf>| packages.values().all(|at| at.is_dir());
    let before = std::fs::read(&file).ok();
    let before = before.and_then(|text| serde_json::from_slice(&text).ok());
    if let Some(packages) = before.filter(stands) {
        return Ok(packages);
    }
    let said = "kcl mod metadata --update";
    let mirror = mirrored(Mirror::of(cox, None, None))?;
    for name in [MODULE, LOCK] {
        mirrored(mirror.copies(cox, name))?;
    }
    let mut command = Command::new(kcl);
    command.args(["mod", "metadata", "--update"]);
    command.current_dir(mirror.0.path());
    at_home(&mut command, tools);
    let answered = wrote(&mut command, said, object)?;
    let answered: Metadata = serde_json::from_str(&answered)
        .map_err(|error| vec![format!("what `{said}` answered does not read: {error}")])?;
    let mut packages = BTreeMap::new();
    for (name, package) in answered.packages {
        if !package.manifest_path.is_dir() {
            return Err(vec![format!(
                "`{said}` did not find the package `{name}`, which `{COX}/{MODULE}` depends on"
            )]);
        }
        packages.insert(name, package.manifest_path);
    }
    // Kept whole or not at all: another reading may keep the same.
    let whole = serde_json::to_vec(&packages).unwrap_or_default();
    let partly = kept.join(mirror.0.path().file_name().unwrap_or_default());
    let keep = std::fs::create_dir_all(&kept)
        .and_then(|()| std::fs::write(&partly, whole))
        .and_then(|()| std::fs::rename(&partly, &file));
    if let Err(error) = keep {
        tracing::warn!(file = %file.display(), "where the packages are was not kept: {error}");
    }
    Ok(packages)
}

/// What `kcl` collects of what Cox inserts in `repository`.
fn collected(
    repository: &Path,
    kcl: &Path,
    tools: &Tools,
    inserts: Inserts,
) -> Result<String, Vec<String>> {
    let mut command = Command::new(kcl);
    command.arg("run");
    let mirror = match inserts {
        Inserts::Package => {
            let cox = repository.join(COX);
            let packages = resolved(&cox, kcl, tools)?;
            command.args(sources(&cox, inserts)).arg(COLLECTOR);
            for (name, at) in packages {
                let mut is_at = std::ffi::OsString::from(format!("{name}="));
                is_at.push(at);
                command.arg("-E").arg(is_at);
            }
            Mirror::of(&cox, Some(BARE), Some(COLLECT))
        }
        Inserts::Legacy => {
            let ael = repository.join(AEL);
            command.args(sources(&ael, inserts)).arg(COLLECTOR);
            let collect = COLLECT.replacen("import cox", COLLECT_FROM_AEL, 1);
            let mirror = Mirror::of(&ael, None, Some(&collect));
            mirror.and_then(|mirror| mirror.copies(&ael, MODULE).map(|()| mirror))
        }
    };
    let mirror = mirrored(mirror)?;
    command.args(["--format", "json", "--disable_none"]);
    command.current_dir(mirror.0.path());
    at_home(&mut command, tools);
    wrote(&mut command, "kcl run", object)
}
