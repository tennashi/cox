//! The agents a chat can talk to, each an ACP agent Cox starts with a
//! command of its own:
//!
//! 1. The agent of the command line, which every chat talks to until the
//!    human chooses another.
//! 2. The agents the human lists in `agents.json`, where Cox keeps what
//!    lasts (see [`crate::host::storage`]), each by its `name`, with its
//!    `command`, as the command line gives one, and, if it has one, its
//!    `env`, the variables its program runs with. The file is the
//!    human's alone (mode 0600), as `mcp.json` is: a variable may hold a
//!    secret.
//! 3. The agents of the [ACP Registry](https://agentclientprotocol.com),
//!    which Cox fetches as it starts, and keeps for the runs that cannot,
//!    of those it runs through `npx` or `uvx`, or whose program it
//!    downloads, for the platform it runs on, when the registry gives the
//!    archive's SHA-256 to check it by (see [`download`]). `COX_REGISTRY`
//!    names another registry, as a mirror of one's own, or else
//!    `registry` in `settings.json`, as `{"registry":
//!    "https://mirror.example.com/registry.json"}`.
//!
//! With no agent on the command line, a new chat talks to the agent
//! `settings.json` names: one of the human's, or else one of the
//! registry's, by the name the registry gives it.
//!
//! An agent of the registry whose program the human installed already,
//! as with Homebrew or `npm install -g`, runs that program, where it is
//! on Cox's `PATH`, not one Cox fetches or downloads (see `installed.rs`).
//! Cox looks for it as it starts, as the registry arrives, and as a chat
//! starts its agent.
//!
//! Of several programs of an agent on this machine, the human chooses
//! which runs, or has what Cox fetches run over them all (see
//! [`crate::programs::binaries`]). An agent the human turned off is offered to no
//! one to choose, while a chat that talks to it goes on doing so (see
//! [`Agents::offered`]).
//!
//! An agent of the registry that runs the package one of the human's
//! agents runs, or the program one of them runs, is left out, the human's
//! being the one they set up, and the human's takes its name from the
//! registry.

pub mod check;
pub mod download;
mod installed;
pub mod line;
pub mod listing;
mod off;
mod web;

use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::ffi::{OsStr, OsString};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, PoisonError};

use anyhow::Context as _;
use serde::Deserialize;

use crate::host::storage::Kept;
use crate::programs::binaries::{self, Choice, Managed, Prefers, Runs};

pub use download::Download;
pub use off::{agents_off, set_agent_off};

/// Where the registry is.
pub const REGISTRY: &str = "https://cdn.agentclientprotocol.com/registry/v1/latest/registry.json";

/// What the agents of the registry are listed under.
pub const REGISTRY_GROUP: &str = "ACP Registry";

/// The programs that run a package by its name, fetching it first.
const RUNNERS: [&str; 4] = ["npx", "bunx", "pnpx", "uvx"];

/// An agent a chat can talk to.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Known {
    /// What Cox keeps it by, as the agent of a chat.
    pub id: String,
    /// What the human knows it by.
    pub name: String,
    /// The program, and its arguments, ahead of which `NAME=value` sets
    /// the program's environment.
    pub command: Vec<String>,
    /// Whether it is of the registry, not one of the human's.
    pub listed: bool,
    /// How Cox comes by the program `command` runs.
    pub program: Program,
}

/// How Cox comes by the program an agent's command runs.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Program {
    /// As the command names it: a runner such as `npx`, which fetches the
    /// package it runs, or a program the human named.
    Named,
    /// Downloaded by Cox, for an agent of the registry: the command then
    /// runs the program as the archive has it, from where Cox unpacks it.
    Downloaded(Download),
    /// Installed by the human, for an agent of the registry, and found
    /// here on Cox's `PATH`: the command runs it from there.
    Installed(PathBuf),
}

impl Program {
    /// What the choice of an agent says of its program: that Cox
    /// downloads it, as that takes a while the first time, or where it
    /// runs it from, when it is one the human installed.
    #[must_use]
    pub fn said(&self) -> Option<String> {
        match self {
            Self::Named => None,
            Self::Downloaded(download) => Some(format!("Downloads {}", download.version)),
            Self::Installed(path) => Some(format!("Installed: {}", path.display())),
        }
    }
}

impl Known {
    /// The agent of `command`, as the command line gives it, named after
    /// what it runs: the package a runner such as `npx` runs, without its
    /// version and scope, or else the program, or "No agent" for none.
    #[must_use]
    pub fn of_command(command: Vec<String>) -> Self {
        let name = match package(&command) {
            Some(package) => {
                let package = without_version(package);
                package.rsplit('/').next().unwrap_or(package).to_owned()
            }
            None => program(&command).map_or_default(|program| {
                Path::new(program)
                    .file_name()
                    .map_or(program.to_owned(), |name| {
                        name.to_string_lossy().into_owned()
                    })
            }),
        };
        Self {
            id: name.clone(),
            // As when the system opens Cox and the settings name none.
            name: if command.is_empty() {
                "No agent".to_owned()
            } else {
                name
            },
            command,
            listed: false,
            program: Program::Named,
        }
    }
}

/// The agents a chat can talk to, the first being the one it starts
/// with, shared by every chat, as the registry arrives.
#[derive(Clone)]
pub struct Agents(Arc<Mutex<Lists>>);

/// The human's agents, and the registry's.
struct Lists {
    /// The agent of the command line, if it gives one.
    command: Vec<String>,
    /// The agent the settings name for a new chat to talk to, which it
    /// does while the command line gives none.
    named: Option<String>,
    own: Vec<Known>,
    /// The registry's agents, each as the registry runs it.
    listed: Vec<Known>,
    /// The `PATH` on which the agents' programs are looked for, empty to
    /// look for none.
    path: OsString,
    looked: Looked,
}

/// What Cox found on this machine, and in `settings.json`, when it last
/// looked.
#[derive(Default)]
struct Looked {
    /// The programs of the registry's agents found installed, in the
    /// order of the `PATH`, each by its agent's id.
    installed: HashMap<String, Vec<installed::Found>>,
    /// The programs the commands of the human's agents may run, in the
    /// order of the `PATH`, each by its agent's id.
    named: HashMap<String, Vec<PathBuf>>,
    /// The programs of the registry's agents that Cox downloaded, each by
    /// its agent's id.
    downloaded: HashMap<String, PathBuf>,
    /// Which program the human chose to run of an agent, by its id.
    choices: HashMap<String, Choice>,
    /// The ids of the agents the human turned off.
    off: BTreeSet<String>,
}

impl Looked {
    /// Looks on `path`, a `PATH`, for the programs of `own`, the human's
    /// agents, and of `listed`, the registry's, and reads what the human
    /// chose of them. It reads folders and `settings.json`, so it is not
    /// for where the window draws.
    fn look(own: &[Known], listed: &[Known], path: &OsStr) -> Self {
        let here = std::env::current_dir().unwrap_or_default();
        let named = own
            .iter()
            .filter_map(|known| {
                let found = binaries::programs(program(&known.command)?, path, &here);
                (!found.is_empty()).then(|| (known.id.clone(), found))
            })
            .collect();
        let downloaded = listed
            .iter()
            .filter_map(|known| {
                let Program::Downloaded(download) = &known.program else {
                    return None;
                };
                let folder = download::installed_at(Kept::Downloads, &known.id, &download.version)?;
                let command = located(&known.command, &folder);
                Some((known.id.clone(), PathBuf::from(program(&command)?)))
            })
            .collect();
        Self {
            installed: installed::installed(listed, path),
            named,
            downloaded,
            choices: binaries::choices(binaries::Kind::Agent),
            off: agents_off(),
        }
    }
}

impl Lists {
    /// The programs of `listed`, an agent of the registry, found
    /// installed.
    fn installed(&self, listed: &Known) -> &[installed::Found] {
        self.looked
            .installed
            .get(&listed.id)
            .map_or(&[], Vec::as_slice)
    }

    /// The programs the command of `own`, one of the human's agents, may
    /// run.
    fn named(&self, own: &Known) -> &[PathBuf] {
        self.looked.named.get(&own.id).map_or(&[], Vec::as_slice)
    }

    /// What Cox fetches of `listed`, an agent of the registry.
    fn managed(&self, listed: &Known) -> Managed {
        match &listed.program {
            Program::Downloaded(download) => Managed::Download {
                version: download.version.clone(),
                installed: self.looked.downloaded.get(&listed.id).cloned(),
            },
            Program::Named => runner(&listed.command)
                .map_or(Managed::None, |runner| Managed::Runner(runner.to_owned())),
            Program::Installed(_) => Managed::None,
        }
    }

    /// The program of `listed`, an agent of the registry, that runs of
    /// those found installed, if one of them does, not what Cox fetches.
    fn runs_installed(&self, listed: &Known) -> Option<&installed::Found> {
        let installed = self.installed(listed);
        let choice = self.looked.choices.get(&listed.id);
        match binaries::resolve(installed, &self.managed(listed), choice, Prefers::Path) {
            Runs::At(at) => installed.get(at),
            Runs::Managed | Runs::Nothing => None,
        }
    }

    /// `listed`, an agent of the registry, running its program where it
    /// was found installed, or as the registry runs it.
    fn located(&self, listed: &Known) -> Known {
        match self.runs_installed(listed) {
            Some(found) => Known {
                command: found.command.clone(),
                program: Program::Installed(found.path.clone()),
                ..listed.clone()
            },
            None => listed.clone(),
        }
    }

    /// `own`, one of the human's agents, running the program the human
    /// chose of those its command may run, or as its command is written.
    fn chosen(&self, own: &Known) -> Known {
        let named = self.named(own);
        let choice = self.looked.choices.get(&own.id);
        let runs = binaries::resolve(named, &Managed::None, choice, Prefers::Path);
        match runs.named(named) {
            Some(path) => Known {
                command: with_program(&own.command, path),
                ..own.clone()
            },
            None => own.clone(),
        }
    }

    /// Whether `own`, one of the human's agents, runs what `listed`, an
    /// agent of the registry, runs: its package, or its program where it
    /// was found installed.
    fn same(&self, own: &Known, listed: &Known) -> bool {
        let package = runs(own).is_some_and(|package| runs(listed) == Some(package));
        package
            || self.runs_installed(listed).is_some_and(|found| {
                program(&own.command).is_some_and(|program| Path::new(program) == found.path)
            })
    }

    /// Every agent (see [`Agents::all`]).
    fn all(&self) -> Vec<Known> {
        let mut all: Vec<Known> = self
            .own
            .iter()
            .map(|own| {
                let named = self.listed.iter().find(|listed| self.same(own, listed));
                Known {
                    name: named.map_or_else(|| own.name.clone(), |listed| listed.name.clone()),
                    ..self.chosen(own)
                }
            })
            .collect();
        all.extend(
            self.listed
                .iter()
                .filter(|listed| !self.own.iter().any(|own| self.same(own, listed)))
                .map(|listed| self.located(listed)),
        );
        if let Some(at) = self.named_listed(&all) {
            all[0] = all.remove(at);
        }
        all
    }

    /// Where in `all`, every agent with the human's first, the agent of
    /// the registry is that a new chat talks to: the one the settings
    /// name, while the command line gives no agent and the human lists
    /// none of that name, so that no agent comes first.
    fn named_listed(&self, all: &[Known]) -> Option<usize> {
        let named = self.named.as_deref()?;
        if !self.command.is_empty() || !all.first()?.command.is_empty() {
            return None;
        }
        all.iter()
            .position(|known| known.listed && known.name == named)
    }

    /// Every agent (see [`Agents::with_off`]).
    fn with_off(&self) -> Vec<(Known, bool)> {
        self.all()
            .into_iter()
            .enumerate()
            .map(|(at, known)| {
                let off = at > 0 && self.looked.off.contains(&known.id);
                (known, off)
            })
            .collect()
    }

    /// The agents to choose from: every one but those off (see
    /// [`Agents::with_off`]), of which the one kept as `kept` stays, the
    /// one a chat talks to already.
    fn offered(&self, kept: Option<&str>) -> Vec<Known> {
        self.with_off()
            .into_iter()
            .filter(|(known, off)| !off || kept == Some(known.id.as_str()))
            .map(|(known, _)| known)
            .collect()
    }
}

impl Agents {
    /// The agents of `command`, the agent of the command line, then
    /// `own`, those the human listed, then `listed`, those of the
    /// registry.
    #[must_use]
    pub fn new(command: Vec<String>, own: Vec<Known>, listed: Vec<Known>) -> Self {
        Self::arranged(command, None, own, listed)
    }

    /// The agents of `named`, the one of `own` a new chat talks to, then
    /// the rest of `own`, then `listed`; or, when `own` has none of that
    /// name, the one of `listed` named so, then `own`, then the rest of
    /// `listed`; or, when neither has one, as [`Self::new`] has them with
    /// no command, which a chat says it cannot start.
    #[must_use]
    pub fn named(named: &str, own: Vec<Known>, listed: Vec<Known>) -> Self {
        Self::arranged(Vec::new(), Some(named), own, listed)
    }

    /// The agents of `command`, or of `named` with none, then `own`, then
    /// `listed`.
    fn arranged(
        command: Vec<String>,
        named: Option<&str>,
        own: Vec<Known>,
        listed: Vec<Known>,
    ) -> Self {
        let own = first(&command, named, own, &listed);
        Self(Arc::new(Mutex::new(Lists {
            command,
            named: named.map(str::to_owned),
            own,
            listed,
            path: OsString::new(),
            looked: Looked::default(),
        })))
    }

    /// Looks on `path`, a `PATH`, from now on, for the programs of the
    /// agents that the human installed.
    #[must_use]
    pub fn on_path(self, path: OsString) -> Self {
        self.lock().path = path;
        self.locate();
        self
    }

    /// The agents of `command`, the agent of the command line, with those
    /// the human listed in `agents.json` and those of the registry as Cox
    /// kept it last, where Cox keeps what lasts. With no command, as when
    /// the system opens Cox, a new chat talks to the agent of `agents.json`
    /// that `named` names, as `settings.json` names it.
    #[must_use]
    pub fn read(command: Vec<String>, named: Option<&str>) -> Self {
        let own = own().unwrap_or_else(|error| {
            tracing::error!("the agents the human lists are left out: {error:#}");
            Vec::new()
        });
        let listed = registry_path()
            .and_then(|path| std::fs::read_to_string(path).ok())
            .map_or_default(|text| {
                registry(&text).unwrap_or_else(|error| {
                    tracing::error!("the registry Cox kept cannot be read: {error:#}");
                    Vec::new()
                })
            });
        Self::arranged(command, named, own, listed)
            .on_path(std::env::var_os("PATH").unwrap_or_default())
    }

    /// Reads `agents.json` again, as the human changed it, the agent a
    /// new chat talks to being, with no command, the one `named` names now,
    /// as `settings.json` names it. When it cannot be read, as while it is
    /// written, the agents stay as they were.
    pub fn reload(&self, named: Option<&str>) {
        match own() {
            Ok(own) => self.relist(named, own),
            Err(error) => tracing::warn!("the agents stay as they were: {error:#}"),
        }
    }

    /// Lists `own` as the human's agents from now on, after the agent of
    /// the command line, or with none, the one of them `named` names.
    fn relist(&self, named: Option<&str>, own: Vec<Known>) {
        {
            let mut lists = self.lock();
            lists.own = first(&lists.command, named, own, &lists.listed);
            lists.named = named.map(str::to_owned);
        }
        self.locate();
    }

    /// Talks first to `command` from now on, the agent of the command line
    /// of the window that came last, or, with none, to the agent of
    /// `agents.json` that `named` names.
    pub fn command(&self, command: Vec<String>, named: Option<&str>) {
        let own = own().unwrap_or_else(|error| {
            tracing::error!("the agents the human lists are left out: {error:#}");
            Vec::new()
        });
        {
            let mut lists = self.lock();
            lists.command = command;
            lists.own = first(&lists.command, named, own, &lists.listed);
            lists.named = named.map(str::to_owned);
        }
        self.locate();
    }

    /// Whether the command line gave the agent a new chat talks to, ahead
    /// of the one `settings.json` names.
    #[must_use]
    pub fn commanded(&self) -> bool {
        !self.lock().command.is_empty()
    }

    /// Fetches the registry on a thread of its own, and lists its agents
    /// once it has, keeping it for the runs that cannot fetch it.
    pub fn fetch(&self) {
        let agents = self.clone();
        std::thread::spawn(move || {
            let fetched = fetch().and_then(|text| Ok((registry(&text)?, text)));
            match fetched {
                Ok((listed, text)) => {
                    if let Some(path) = registry_path()
                        && let Err(error) = crate::host::storage::write_whole(&path, text)
                    {
                        tracing::warn!("the registry is not kept for later runs: {error}");
                    }
                    agents.list(listed);
                }
                Err(error) => {
                    tracing::warn!("the registry's agents are as Cox kept them: {error:#}");
                }
            }
        });
    }

    /// Lists `listed` as the agents of the registry from now on.
    pub fn list(&self, listed: Vec<Known>) {
        self.lock().listed = listed;
        self.locate();
    }

    /// Looks again for the programs of the agents that the human
    /// installed, as one may have been installed, or taken away, since Cox
    /// last looked, and reads again which of them the human chose to run,
    /// and which agents they turned off. It reads the folders of the
    /// `PATH` and `settings.json`, so it is not for where the window
    /// draws.
    pub fn locate(&self) {
        let (own, listed, path) = {
            let lists = self.lock();
            (lists.own.clone(), lists.listed.clone(), lists.path.clone())
        };
        let looked = Looked::look(&own, &listed, &path);
        let mut lists = self.lock();
        // What was found is of the agents as they were looked for: those
        // that arrived meanwhile were looked for as they were listed.
        if lists.own == own && lists.listed == listed && lists.path == path {
            lists.looked = looked;
        }
    }

    /// Every agent, the one a chat starts with first: the human's, which
    /// take the names the registry gives what they run, then the
    /// registry's that run something else, each running the program the
    /// human chose of it, or else its program where it was last found
    /// installed. Those the human turned off are among them, for a chat
    /// that talks to one (see [`Self::offered`]).
    #[must_use]
    pub fn all(&self) -> Vec<Known> {
        self.lock().all()
    }

    /// Every agent (see [`Self::all`]), each with whether it is off: one
    /// the human turned off, which only a chat that talks to it chooses.
    /// The first is never off, being the one a new chat talks to.
    #[must_use]
    pub fn with_off(&self) -> Vec<(Known, bool)> {
        self.lock().with_off()
    }

    /// The agents to choose from: every one (see [`Self::all`]) but those
    /// off (see [`Self::with_off`]).
    #[must_use]
    pub fn offered(&self) -> Vec<Known> {
        self.lock().offered(None)
    }

    /// The agents a chat that talks to the one kept as `id` chooses from:
    /// those offered (see [`Self::offered`]), with its own among them,
    /// though it is off.
    #[must_use]
    pub fn offered_to(&self, id: &str) -> Vec<Known> {
        self.lock().offered(Some(id))
    }

    /// The programs of the agent kept as `id` on this machine, what Cox
    /// fetches of it, and which runs, as Cox last looked (see
    /// [`Self::locate`]); none when there is no such agent. No program
    /// was asked its version (see [`binaries::Binary::versioned`]).
    #[must_use]
    pub fn binary(&self, id: &str) -> Option<binaries::Binary> {
        let lists = self.lock();
        let choice = lists.looked.choices.get(id);
        if let Some(own) = lists.own.iter().find(|own| own.id == id) {
            let named = lists.named(own).to_vec();
            return Some(binaries::Binary::of(
                named,
                Managed::None,
                choice,
                Prefers::Path,
            ));
        }
        let listed = lists.listed.iter().find(|listed| listed.id == id)?;
        let installed = lists.installed(listed);
        let found = installed.iter().map(|found| found.path.clone()).collect();
        Some(binaries::Binary::of(
            found,
            lists.managed(listed),
            choice,
            Prefers::Path,
        ))
    }

    /// Downloads the program of the agent kept as `id` now, one of the
    /// registry whose program Cox downloads, unless it is there already,
    /// after `told` is told so, in place of the first time a chat starts
    /// it. It blocks until the program is unpacked, so it runs on a
    /// thread of its own.
    ///
    /// # Errors
    ///
    /// When Cox downloads no program of such an agent, or it cannot be
    /// downloaded, checked or unpacked.
    pub fn install(&self, id: &str, told: &dyn Fn(String)) -> anyhow::Result<()> {
        let download = {
            let lists = self.lock();
            lists
                .listed
                .iter()
                .find(|listed| listed.id == id)
                .and_then(|listed| match &listed.program {
                    Program::Downloaded(download) => Some(download.clone()),
                    Program::Named | Program::Installed(_) => None,
                })
        }
        .with_context(|| format!("Cox downloads no program of an agent {id}"))?;
        download::installed(Kept::Downloads, id, &download, told)?;
        self.locate();
        Ok(())
    }

    /// The agent kept as `id`, or the one a chat starts with, when there is
    /// no such agent, or none was chosen.
    #[must_use]
    pub fn of(&self, id: Option<&str>) -> Known {
        let all = self.all();
        id.and_then(|id| all.iter().find(|known| known.id == id))
            .unwrap_or(&all[0])
            .clone()
    }

    /// The agent `named` names, as an agent or the human's settings name
    /// one: by the id Cox keeps it by, or by the name the human knows it
    /// by, whatever the case, the one whose id is as written first.
    ///
    /// # Errors
    ///
    /// When Cox knows no such agent, with the names of those it offers,
    /// for who named it to choose from.
    pub fn named_as(&self, named: &str) -> Result<Known, String> {
        let lists = self.lock();
        let all = lists.all();
        let named = named.trim();
        let same = |text: &str| text.to_lowercase() == named.to_lowercase();
        all.iter()
            .find(|known| known.id == named)
            .or_else(|| {
                all.iter()
                    .find(|known| same(&known.name) || same(&known.id))
            })
            .cloned()
            .ok_or_else(|| {
                let known: Vec<String> = lists
                    .offered(None)
                    .iter()
                    .filter(|known| !known.command.is_empty())
                    .map(|known| format!("`{}`", known.name))
                    .collect();
                format!(
                    "Cox knows no agent `{named}`: it knows {}",
                    known.join(", ")
                )
            })
    }

    fn lock(&self) -> std::sync::MutexGuard<'_, Lists> {
        self.0.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

/// An agent as `agents.json` lists it.
#[derive(Deserialize)]
struct Own {
    name: String,
    command: Vec<String>,
    #[serde(default)]
    env: BTreeMap<String, String>,
}

/// The agents `path` lists, as
/// `[{"name": ..., "command": [...], "env": {"NAME": "value"}}]`, each
/// running its command with what its `env` sets (see [`with_env`]). The
/// file is made the human's alone, when others may read it.
fn read_own(path: &Path) -> anyhow::Result<Vec<Known>> {
    let text = std::fs::read_to_string(path)?;
    crate::host::storage::tighten(path);
    let own: Vec<Own> = serde_json::from_str(&text)?;
    Ok(own
        .into_iter()
        .filter(|own| !own.command.is_empty())
        .map(|own| Known {
            id: own.name.clone(),
            command: with_env(&own.name, &own.env, own.command),
            name: own.name,
            listed: false,
            program: Program::Named,
        })
        .collect())
}

/// `command`, the command of the agent `agents.json` lists as `name`,
/// with what `env` sets ahead of it, as `NAME=value`: what the command
/// sets itself comes after, and so stays. A name no shell would take, as
/// one with a `-`, is left out, since it would read as the program.
pub(crate) fn with_env(
    name: &str,
    env: &BTreeMap<String, String>,
    command: Vec<String>,
) -> Vec<String> {
    let (set, left_out): (BTreeMap<_, _>, BTreeMap<_, _>) =
        env.iter().partition(|(variable, _)| is_variable(variable));
    for variable in left_out.keys() {
        // Its value may be a secret, so only its name is said.
        tracing::warn!(
            agent = name,
            "agents.json sets {variable:?}, which is no name of a variable, and is left out"
        );
    }
    set.into_iter()
        .map(|(variable, value)| format!("{variable}={value}"))
        .chain(command)
        .collect()
}

/// Whether `name` names a variable of the environment: letters, digits
/// and `_`, not starting with a digit.
fn is_variable(name: &str) -> bool {
    !name.starts_with(|first: char| first.is_ascii_digit())
        && !name.is_empty()
        && name.chars().all(|c| c.is_ascii_alphanumeric() || c == '_')
}

/// The agents of `command`, the agent of the command line, or with none,
/// of the one of `own` that `named` names, then the rest of `own`. When
/// `own` has none of that name, no agent comes first, for the one of
/// `listed`, the registry's, named so to take its place (see
/// [`Lists::all`]).
fn first(
    command: &[String],
    named: Option<&str>,
    mut own: Vec<Known>,
    listed: &[Known],
) -> Vec<Known> {
    let at = named.filter(|_| command.is_empty()).and_then(|named| {
        let at = own.iter().position(|known| known.name == named);
        if at.is_none() && listed.iter().all(|known| known.name != named) {
            tracing::error!("Cox knows no agent named {named}, which settings.json names");
        }
        at
    });
    let first = match at {
        Some(at) => own.remove(at),
        None => Known::of_command(command.to_vec()),
    };
    let mut all = vec![first];
    for known in own {
        if all.iter().all(|other| other.id != known.id) {
            all.push(known);
        }
    }
    all
}

/// The agents the human lists in `agents.json`, none when there is no
/// such file.
fn own() -> anyhow::Result<Vec<Known>> {
    let Some(path) = crate::host::storage::path(crate::host::storage::Kept::Agents) else {
        return Ok(Vec::new());
    };
    if !path.exists() {
        return Ok(Vec::new());
    }
    read_own(&path).with_context(|| format!("{} cannot be read", path.display()))
}

/// Where Cox keeps the registry as it fetched it last.
fn registry_path() -> Option<PathBuf> {
    crate::host::storage::path(crate::host::storage::Kept::Registry)
}

/// The key of `settings.json` that names another registry.
pub const REGISTRY_SETTING: &str = "registry";

/// Where the registry is fetched from: what `COX_REGISTRY` names, `env`,
/// or else what `settings.json` holds as `registry`, `kept`, or else the
/// ACP Registry.
fn registry_at(env: Option<String>, kept: Option<&serde_json::Value>) -> String {
    env.or_else(|| kept?.as_str().map(str::to_owned))
        .unwrap_or_else(|| REGISTRY.to_owned())
}

/// The registry, as its JSON: the ACP Registry, or the one
/// `COX_REGISTRY` or the settings name.
fn fetch() -> anyhow::Result<String> {
    let registry = registry_at(
        std::env::var("COX_REGISTRY").ok(),
        crate::settings::kept(REGISTRY_SETTING).as_ref(),
    );
    web::text(&registry, &[], web::LIST)
}

/// The registry, as it lists its agents.
#[derive(Deserialize)]
struct Registry {
    agents: Vec<Listed>,
}

#[derive(Deserialize)]
struct Listed {
    id: String,
    name: String,
    #[serde(default)]
    version: String,
    distribution: Distribution,
}

/// How an agent of the registry runs: of these, through `npx` or `uvx`,
/// or as a program downloaded for the platform, by its name, such as
/// `linux-x86_64`.
#[derive(Deserialize)]
struct Distribution {
    npx: Option<Run>,
    uvx: Option<Run>,
    binary: Option<HashMap<String, Binary>>,
}

/// A program to download for a platform: the archive that has it, the
/// archive's SHA-256, and the program, as the archive has it, with the
/// arguments and the environment it runs with.
#[derive(Deserialize)]
struct Binary {
    archive: String,
    sha256: Option<String>,
    cmd: String,
    #[serde(default)]
    args: Vec<String>,
    #[serde(default)]
    env: BTreeMap<String, String>,
}

/// The package a runner runs, with the arguments and the environment it
/// runs with.
#[derive(Deserialize)]
struct Run {
    package: String,
    #[serde(default)]
    args: Vec<String>,
    #[serde(default)]
    env: BTreeMap<String, String>,
}

/// The agents of the registry whose JSON is `text` that Cox can run on
/// this platform, each kept as `registry:` and its id.
fn registry(text: &str) -> anyhow::Result<Vec<Known>> {
    registry_for(text, &download::platform())
}

/// The agents of the registry whose JSON is `text` that Cox can run on
/// `platform`: through a runner when it can, or else downloading the
/// program for `platform`, when the registry gives the SHA-256 of its
/// archive, to check it by.
fn registry_for(text: &str, platform: &str) -> anyhow::Result<Vec<Known>> {
    let registry: Registry = serde_json::from_str(text)?;
    Ok(registry
        .agents
        .into_iter()
        .filter_map(|listed| {
            let id = format!("registry:{}", listed.id);
            let (command, program) = match listed.distribution {
                Distribution {
                    npx: Some(package), ..
                } => (run(&["npx", "-y"], package), Program::Named),
                Distribution {
                    uvx: Some(package), ..
                } => (run(&["uvx"], package), Program::Named),
                Distribution {
                    binary: Some(mut binaries),
                    ..
                } => {
                    let binary = binaries.remove(platform)?;
                    let download = Download {
                        version: listed.version,
                        archive: binary.archive,
                        sha256: binary.sha256?,
                    };
                    let command = assignments(&binary.env)
                        .chain([binary.cmd])
                        .chain(binary.args)
                        .collect();
                    (command, Program::Downloaded(download))
                }
                _ => return None,
            };
            Some(Known {
                id,
                name: listed.name,
                command,
                listed: true,
                program,
            })
        })
        .collect())
}

/// The command that runs `package` with `runner`.
fn run(runner: &[&str], package: Run) -> Vec<String> {
    assignments(&package.env)
        .chain(runner.iter().map(|&arg| arg.to_owned()))
        .chain([package.package])
        .chain(package.args)
        .collect()
}

/// `env`, as the `NAME=value` ahead of a program.
fn assignments(env: &BTreeMap<String, String>) -> impl Iterator<Item = String> + '_ {
    env.iter().map(|(name, value)| format!("{name}={value}"))
}

/// `command`, the command of an agent whose program Cox downloaded and
/// unpacked in `folder`, with the program as the archive has it, such as
/// `./amp-acp`, found there.
#[must_use]
pub fn located(command: &[String], folder: &Path) -> Vec<String> {
    let mut command = command.to_vec();
    if let Some(program) = command.iter_mut().find(|arg| !is_assignment(arg)) {
        let relative = program.trim_start_matches("./");
        *program = folder.join(relative).to_string_lossy().into_owned();
    }
    command
}

/// `command` running the program at `path` in place of the one it
/// names, with what it sets of the environment and its arguments as they
/// were.
fn with_program(command: &[String], path: &Path) -> Vec<String> {
    let mut command = command.to_vec();
    if let Some(program) = command.iter_mut().find(|arg| !is_assignment(arg)) {
        *program = path.to_string_lossy().into_owned();
    }
    command
}

/// The runner `command` runs a package with, such as `npx`, by its name,
/// when its program is one.
fn runner(command: &[String]) -> Option<&str> {
    package_at(command)?;
    Path::new(program(command)?).file_name()?.to_str()
}

/// `command` with its program, when a relative path names it, as
/// `./agent`, named from `folder`, so that it names the same program
/// wherever Cox runs.
#[must_use]
pub fn named_from(command: &[String], folder: &Path) -> Vec<String> {
    let mut command = command.to_vec();
    if let Some(program) = command.iter_mut().find(|arg| !is_assignment(arg))
        && program.contains('/')
    {
        *program = crate::host::storage::named_from(Path::new(&*program), folder)
            .to_string_lossy()
            .into_owned();
    }
    command
}

/// `command` running the package its runner runs, such as `npx`,
/// without the version the registry pins, so that it runs the package's
/// latest, as the human's own agents do.
#[must_use]
pub fn unpinned(command: &[String]) -> Vec<String> {
    let mut command = command.to_vec();
    if let Some(at) = package_at(&command) {
        let unpinned = without_version(&command[at]).to_owned();
        command[at] = unpinned;
    }
    command
}

/// The package `known` runs, without its version, when a runner runs
/// one.
fn runs(known: &Known) -> Option<&str> {
    package(&known.command).map(without_version)
}

/// The program `command` runs, past what it sets of the environment.
fn program(command: &[String]) -> Option<&str> {
    command
        .iter()
        .map(String::as_str)
        .find(|arg| !is_assignment(arg))
}

/// Whether `arg` sets a variable of the environment, as `NAME=value`.
fn is_assignment(arg: &str) -> bool {
    arg.split_once('=').is_some_and(|(name, _)| {
        !name.is_empty() && name.chars().all(|c| c.is_ascii_alphanumeric() || c == '_')
    })
}

/// The package `command` runs, with its version if it names one, when
/// its program is a runner such as `npx`.
fn package(command: &[String]) -> Option<&str> {
    package_at(command).map(|at| command[at].as_str())
}

/// Where in `command` the package it runs is, when its program is a
/// runner such as `npx`.
fn package_at(command: &[String]) -> Option<usize> {
    let runner = command.iter().position(|arg| !is_assignment(arg))?;
    let name = Path::new(&command[runner]).file_name()?.to_str()?;
    if !RUNNERS.contains(&name) {
        return None;
    }
    (runner + 1..command.len()).find(|&at| !command[at].starts_with('-'))
}

/// `package` without the version it names: `@scope/name@1.0` as
/// `@scope/name`, and `name==1.0` as `name`.
fn without_version(package: &str) -> &str {
    if let Some((name, _)) = package.split_once("==") {
        return name;
    }
    match package.rfind('@') {
        Some(at) if at > 0 => &package[..at],
        _ => package,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn args(command: &str) -> Vec<String> {
        command.split(' ').map(str::to_owned).collect()
    }

    #[test]
    fn the_registry_is_the_one_cox_registry_names_or_else_the_settings() {
        let kept = serde_json::json!("https://mirror.example.com/registry.json");
        assert_eq!(
            registry_at(Some("http://127.0.0.1:9/r.json".to_owned()), Some(&kept)),
            "http://127.0.0.1:9/r.json",
            "COX_REGISTRY goes ahead of the setting"
        );
        assert_eq!(
            registry_at(None, Some(&kept)),
            "https://mirror.example.com/registry.json"
        );
        assert_eq!(registry_at(None, None), REGISTRY);
        assert_eq!(registry_at(None, Some(&serde_json::json!(1))), REGISTRY);
    }

    const REGISTRY_JSON: &str = r#"{
        "version": "1.0.0",
        "agents": [
            {"id": "claude-acp", "name": "Claude Agent", "version": "0.100.0",
             "distribution": {"npx": {"package": "@agentclientprotocol/claude-agent-acp@0.100.0"}}},
            {"id": "amp-acp", "name": "Amp", "version": "1.0.0",
             "distribution": {"binary": {"linux-x86_64": {"archive": "https://example.com/amp.tar.gz", "cmd": "./amp"}}}},
            {"id": "fast-agent", "name": "fast-agent", "version": "0.10.1",
             "distribution": {"uvx": {"package": "fast-agent-acp==0.10.1", "args": ["-x"],
                                      "env": {"FAST_AGENT_MODEL": "codexplan"}}}},
            {"id": "gemini", "name": "Gemini CLI", "version": "0.66.0",
             "distribution": {"npx": {"package": "@google/gemini-cli@0.66.0", "args": ["--acp"]}}}
        ],
        "extensions": []
    }"#;

    #[test]
    fn the_agent_of_the_command_line_is_named_after_what_it_runs() {
        let named = |command| Known::of_command(args(command)).name;
        assert_eq!(
            named("CLAUDE_CODE_ENABLE_TODO_TOOLS=1 npx -y @agentclientprotocol/claude-agent-acp"),
            "claude-agent-acp"
        );
        assert_eq!(named("uvx fast-agent-acp==0.10.1 -x"), "fast-agent-acp");
        assert_eq!(named("/usr/local/bin/opencode acp"), "opencode");
        assert_eq!(named("target/debug/cox-fake-agent tour"), "cox-fake-agent");
    }

    #[test]
    fn an_agents_choice_says_where_its_program_is_installed_or_that_cox_downloads_it() {
        assert_eq!(
            Program::Installed("/opt/homebrew/bin/gemini".into())
                .said()
                .as_deref(),
            Some("Installed: /opt/homebrew/bin/gemini")
        );
        let download = Download {
            version: "1.2.3".to_owned(),
            archive: "https://example.com/opencode.zip".to_owned(),
            sha256: "ab12".to_owned(),
        };
        assert_eq!(
            Program::Downloaded(download).said().as_deref(),
            Some("Downloads 1.2.3")
        );
        assert_eq!(Program::Named.said(), None);
    }

    #[test]
    fn a_thread_that_panicked_as_it_held_the_agents_leaves_them_to_the_rest() {
        let agents = Agents::new(
            args("codex-acp"),
            Vec::new(),
            registry(REGISTRY_JSON).unwrap(),
        );
        let held = agents.clone();
        let panicked = std::thread::spawn(move || {
            let _lists = held.lock();
            panic!("as it holds the agents");
        })
        .join();
        assert!(panicked.is_err() && agents.0.is_poisoned());

        assert!(agents.commanded());
        let id = agents.named_as("Gemini CLI").map(|known| known.id);
        assert_eq!(id, Ok("registry:gemini".to_owned()));
    }

    #[test]
    fn an_agent_is_found_by_its_id_or_its_name_whatever_the_case() {
        let agents = Agents::new(
            args("codex-acp"),
            Vec::new(),
            registry(REGISTRY_JSON).unwrap(),
        );
        let id = |named| agents.named_as(named).map(|known| known.id);
        assert_eq!(id("Claude Agent"), Ok("registry:claude-acp".to_owned()));
        assert_eq!(id(" claude agent "), Ok("registry:claude-acp".to_owned()));
        assert_eq!(id("registry:gemini"), Ok("registry:gemini".to_owned()));
        assert_eq!(id("CODEX-ACP"), Ok("codex-acp".to_owned()));
        assert_eq!(
            id("Claude"),
            Err(
                "Cox knows no agent `Claude`: it knows `codex-acp`, `Claude Agent`, \
                 `fast-agent`, `Gemini CLI`"
                    .to_owned()
            )
        );
    }

    #[test]
    fn the_registry_lists_the_agents_that_npx_or_uvx_runs() {
        let listed = registry(REGISTRY_JSON).unwrap();
        let commands: Vec<(&str, &str, String)> = listed
            .iter()
            .map(|known| {
                (
                    known.id.as_str(),
                    known.name.as_str(),
                    known.command.join(" "),
                )
            })
            .collect();
        assert_eq!(
            commands,
            [
                (
                    "registry:claude-acp",
                    "Claude Agent",
                    "npx -y @agentclientprotocol/claude-agent-acp@0.100.0".to_owned()
                ),
                (
                    "registry:fast-agent",
                    "fast-agent",
                    "FAST_AGENT_MODEL=codexplan uvx fast-agent-acp==0.10.1 -x".to_owned()
                ),
                (
                    "registry:gemini",
                    "Gemini CLI",
                    "npx -y @google/gemini-cli@0.66.0 --acp".to_owned()
                ),
            ]
        );
        assert!(listed.iter().all(|known| known.listed));
    }

    #[test]
    fn with_no_command_a_new_chat_talks_to_the_agent_the_settings_name() {
        let own = |name: &str| Known {
            id: name.to_owned(),
            name: name.to_owned(),
            command: args("my-agent --acp"),
            listed: false,
            program: Program::Named,
        };
        let ids = |agents: &Agents| -> Vec<String> {
            agents.all().into_iter().map(|known| known.id).collect()
        };
        let agents = Agents::named("Claude", vec![own("Codex"), own("Claude")], Vec::new());
        assert_eq!(ids(&agents), ["Claude", "Codex"]);
        assert_eq!(agents.of(None).command, args("my-agent --acp"));

        let agents = Agents::named("Gemini", vec![own("Codex")], Vec::new());
        assert_eq!(ids(&agents), ["", "Codex"]);
        assert_eq!(agents.of(None).name, "No agent");
        assert_eq!(agents.of(None).command, Vec::<String>::new());
    }

    #[test]
    fn with_no_command_a_new_chat_talks_to_the_agent_of_the_registry_the_settings_name() {
        let known = |id: &str, name: &str, command: &str, listed: bool| Known {
            id: id.to_owned(),
            name: name.to_owned(),
            command: args(command),
            listed,
            program: Program::Named,
        };
        let own = || vec![known("Codex", "Codex", "my-agent --acp", false)];
        let listed = || {
            vec![
                known("registry:amp", "Amp", "npx -y amp-acp", true),
                known("registry:gemini", "Gemini CLI", "npx -y gemini --acp", true),
            ]
        };
        let ids = |agents: &Agents| -> Vec<String> {
            agents.all().into_iter().map(|known| known.id).collect()
        };

        let agents = Agents::named("Gemini CLI", own(), listed());
        assert_eq!(ids(&agents), ["registry:gemini", "Codex", "registry:amp"]);
        assert_eq!(agents.of(None).command, args("npx -y gemini --acp"));
        // Turned off, it stays the one a new chat talks to.
        assert_eq!(agents.offered()[0].id, "registry:gemini");

        // The registry arrives after the settings were read.
        let agents = Agents::named("Amp", own(), Vec::new());
        assert_eq!(ids(&agents), ["", "Codex"]);
        agents.list(listed());
        assert_eq!(ids(&agents), ["registry:amp", "Codex", "registry:gemini"]);

        // One of the human's named so goes before the registry's, and
        // the agent of the command line before both.
        let agents = Agents::named("Codex", own(), listed());
        assert_eq!(ids(&agents)[0], "Codex");
        let agents = Agents::new(args("cox-fake-agent tour"), own(), listed());
        agents.relist(Some("Amp"), own());
        assert_eq!(ids(&agents)[0], "cox-fake-agent");
        agents.relist(None, own());
        assert_eq!(ids(&agents)[0], "cox-fake-agent");
    }

    #[test]
    fn a_package_the_registry_pins_runs_unpinned() {
        assert_eq!(
            unpinned(&args(
                "A=1 npx -y @agentclientprotocol/claude-agent-acp@0.101.0 --x"
            )),
            args("A=1 npx -y @agentclientprotocol/claude-agent-acp --x")
        );
        assert_eq!(
            unpinned(&args("uvx fast-agent-acp==0.10.1")),
            args("uvx fast-agent-acp")
        );
        assert_eq!(unpinned(&args("./amp --acp")), args("./amp --acp"));
    }

    #[test]
    fn the_humans_agents_are_listed_again_as_they_change_them() {
        let own = |name: &str| Known {
            id: name.to_owned(),
            name: name.to_owned(),
            command: args("my-agent --acp"),
            listed: false,
            program: Program::Named,
        };
        let ids = |agents: &Agents| -> Vec<String> {
            agents.all().into_iter().map(|known| known.id).collect()
        };
        let agents = Agents::named("Claude", vec![own("Claude")], Vec::new());
        agents.relist(Some("Codex"), vec![own("Claude"), own("Codex")]);
        assert_eq!(ids(&agents), ["Codex", "Claude"]);
        agents.relist(None, vec![own("Claude")]);
        assert_eq!(ids(&agents), ["", "Claude"]);

        // The agent of the command line stays first, whatever the
        // settings name.
        let agents = Agents::new(args("cox-fake-agent tour"), Vec::new(), Vec::new());
        agents.relist(Some("Claude"), vec![own("Claude")]);
        assert_eq!(ids(&agents), ["cox-fake-agent", "Claude"]);
    }

    #[test]
    fn the_humans_agents_come_first_named_as_the_registry_names_what_they_run() {
        let own = vec![Known {
            id: "Mine".to_owned(),
            name: "Mine".to_owned(),
            command: args("my-agent --acp"),
            listed: false,
            program: Program::Named,
        }];
        let agents = Agents::new(
            args("CLAUDE_CODE_ENABLE_TODO_TOOLS=1 npx -y @agentclientprotocol/claude-agent-acp"),
            own,
            Vec::new(),
        );
        let names = |agents: &Agents| -> Vec<(String, String)> {
            agents
                .all()
                .into_iter()
                .map(|known| (known.id, known.name))
                .collect()
        };
        let pair = |id: &str, name: &str| (id.to_owned(), name.to_owned());
        assert_eq!(
            names(&agents),
            [
                pair("claude-agent-acp", "claude-agent-acp"),
                pair("Mine", "Mine")
            ]
        );

        agents.list(registry(REGISTRY_JSON).unwrap());
        assert_eq!(
            names(&agents),
            [
                pair("claude-agent-acp", "Claude Agent"),
                pair("Mine", "Mine"),
                pair("registry:fast-agent", "fast-agent"),
                pair("registry:gemini", "Gemini CLI"),
            ]
        );
        // The human's agent keeps its command, and what it sets.
        assert_eq!(
            agents.of(None).command[0],
            "CLAUDE_CODE_ENABLE_TODO_TOOLS=1"
        );
        assert_eq!(agents.of(Some("registry:gemini")).name, "Gemini CLI");
        assert_eq!(agents.of(Some("gone")).id, "claude-agent-acp");
    }

    #[test]
    fn the_registry_lists_a_program_to_download_for_the_platform_with_its_sha256() {
        let text = r#"{"agents": [
            {"id": "amp-acp", "name": "Amp", "version": "1.0.0",
             "distribution": {"binary": {
                "linux-x86_64": {"archive": "https://example.com/amp.tar.gz", "sha256": "ab12",
                                 "cmd": "./amp", "args": ["acp"], "env": {"AMP_MODE": "acp"}},
                "darwin-aarch64": {"archive": "https://example.com/amp.zip", "cmd": "./amp"}}}}
        ]}"#;
        let listed = registry_for(text, "linux-x86_64").unwrap();
        assert_eq!(listed.len(), 1);
        assert_eq!(listed[0].id, "registry:amp-acp");
        assert_eq!(listed[0].command, args("AMP_MODE=acp ./amp acp"));
        assert_eq!(
            listed[0].program,
            Program::Downloaded(Download {
                version: "1.0.0".to_owned(),
                archive: "https://example.com/amp.tar.gz".to_owned(),
                sha256: "ab12".to_owned(),
            })
        );
        // With no SHA-256 to check it by, or none for the platform, the
        // program is not downloaded.
        assert_eq!(
            registry_for(text, "darwin-aarch64").unwrap(),
            Vec::<Known>::new()
        );
        assert_eq!(
            registry_for(text, "windows-x86_64").unwrap(),
            Vec::<Known>::new()
        );
        assert_eq!(
            located(&listed[0].command, Path::new("/agents/amp/1.0.0")),
            args("AMP_MODE=acp /agents/amp/1.0.0/amp acp")
        );
    }

    #[test]
    fn an_agent_runs_with_what_its_env_sets_and_its_file_is_the_humans_alone() {
        use std::os::unix::fs::PermissionsExt as _;

        let folder = crate::testing::TempDir::new();
        let file = folder.join("agents.json");
        std::fs::write(
            &file,
            r#"[{"name": "Gemini", "command": ["REGION=us", "gemini", "--acp"],
                 "env": {"GOOGLE_CLOUD_PROJECT": "my-project", "REGION": "eu", "NOT-A-NAME": "x"}},
                {"name": "Codex", "command": ["codex-acp"]}]"#,
        )
        .unwrap();
        std::fs::set_permissions(&file, std::fs::Permissions::from_mode(0o644)).unwrap();

        let own = read_own(&file).unwrap();

        // What the command sets itself comes last, which is what holds.
        assert_eq!(
            own[0].command,
            args("GOOGLE_CLOUD_PROJECT=my-project REGION=eu REGION=us gemini --acp")
        );
        assert_eq!(program(&own[0].command), Some("gemini"));
        assert_eq!(own[1].command, args("codex-acp"));
        let mode = std::fs::metadata(&file).unwrap().permissions().mode();
        assert_eq!(mode & 0o777, 0o600, "a variable may hold a secret");
    }

    #[test]
    fn a_version_is_left_out_of_a_package() {
        assert_eq!(
            without_version("@google/gemini-cli@0.66.0"),
            "@google/gemini-cli"
        );
        assert_eq!(without_version("@google/gemini-cli"), "@google/gemini-cli");
        assert_eq!(without_version("cline@3.0.74"), "cline");
        assert_eq!(without_version("fast-agent-acp==0.10.1"), "fast-agent-acp");
    }
}
