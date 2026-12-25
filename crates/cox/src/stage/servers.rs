//! The language servers that the tabs showing code ask what the code
//! means (see [`cox_editor::lsp`]): one for each project and server,
//! started when a tab first needs it, and shared by the tabs of every chat
//! in the project, until Cox quits. Which server knows a file is the
//! project's to say, over the human's `servers.json`, where Cox keeps what
//! lasts, which the settings screen changes (see [`listing`]), over what
//! Cox knows (see [`cox_editor::lsp::servers`]). The app holds them as a
//! global, which the stages find them in.
//!
//! Which program runs a server is the human's to choose, of those on this
//! machine and the one Cox gets (see [`binary`] and [`coxd::binaries`]):
//! with no choice, what Cox gets, where it gets one, or else the program
//! on `PATH`.

pub mod listing;

use std::cell::RefCell;
use std::collections::HashMap;
use std::ffi::OsStr;
use std::path::{Path, PathBuf};
use std::pin::Pin;
use std::rc::Rc;

use cox_editor::lsp::{self, Client, Error, Server, Status, languages};
use gpui::{App, AppContext as _, Context, Entity, Global, Task};

use coxd::agents::download;
use coxd::binaries::{self, Binary, Choice, Kind, Managed, Prefers, Runs};
use coxd::settings::DIRECTORIES;
use coxd::storage::Kept;

/// What starts a server in a project's folder, and answers it once it is
/// ready.
pub type Starter =
    Rc<dyn Fn(Server, PathBuf) -> Pin<Box<dyn Future<Output = Result<Client, Error>> + Send>>>;

/// The language servers of every project.
#[derive(Clone)]
pub struct Servers {
    running: Rc<RefCell<Running>>,
    start: Starter,
}

/// The servers started, by the folder each works in, and their names.
type Running = HashMap<(PathBuf, String), Entity<LanguageServer>>;

impl Global for Servers {}

impl Default for Servers {
    /// Servers started as programs: the one the human chose of each, or
    /// else got as the server says, for one that says where from on this
    /// platform, or found on `PATH` (see [`to_start`]).
    fn default() -> Self {
        Self::new(Rc::new(|server, root| {
            Box::pin(async move {
                let server = to_start(server)
                    .map_err(|error| Error::Io(std::io::Error::other(format!("{error:#}"))))?;
                Client::start(&server, &root).await
            })
        }))
    }
}

impl Servers {
    /// Servers that `start` starts.
    #[must_use]
    pub fn new(start: Starter) -> Self {
        Self {
            running: Rc::default(),
            start,
        }
    }

    /// The server that knows the code of the file at `path`, an absolute
    /// path, for a chat working in `cwd`: started if it was not, if the
    /// project, or Cox, knows a server for the file's language. Started
    /// once, it goes on as it was started until Cox quits, whatever the
    /// project says of it since.
    ///
    /// The server works in the folder [`root_of`] says, so that each of a
    /// project's directories gets one of its own.
    pub fn of(&self, cwd: &Path, path: &Path, cx: &mut App) -> Option<Entity<LanguageServer>> {
        let language = languages::id_of(path)?;
        let user = coxd::storage::path(Kept::Servers);
        let (known, left_out) = lsp::Servers::of_project(user.as_deref(), cwd);
        for why in left_out {
            tracing::warn!("{why}");
        }
        let server = known.of(language)?.clone();
        let root = root_of(cwd, path, &server.markers)?;
        let key = (root, server.name.clone());
        if let Some(running) = self.running.borrow().get(&key) {
            return Some(running.clone());
        }
        let started = (self.start)(server.clone(), key.0.clone());
        let running = cx.new(|cx| LanguageServer::new(server, started, cx));
        self.running.borrow_mut().insert(key, running.clone());
        Some(running)
    }
}

/// The folder a server of a language works in, for the file at `path`,
/// an absolute path, of a chat working in `cwd`: the outermost folder
/// above the file that is a project of the language, as one with one of
/// `markers` is, as a `Cargo.toml` is for Rust, but no further out than
/// `cwd` when the file is in it. When none is, it is the directory of the
/// project the file is in (see [`DIRECTORIES`]), as
/// `<cwd>/directories/cox`, or else `cwd`, for a file in it, and the
/// file's own folder for one that is not.
fn root_of(cwd: &Path, path: &Path, markers: &[String]) -> Option<PathBuf> {
    let folder = path.parent()?;
    let inside = path.starts_with(cwd);
    let marked = folder
        .ancestors()
        .take_while(|folder| !inside || folder.starts_with(cwd))
        .filter(|folder| markers.iter().any(|marker| folder.join(marker).exists()))
        .last();
    if let Some(marked) = marked {
        return Some(marked.to_owned());
    }
    if !inside {
        return Some(folder.to_owned());
    }
    let directories = cwd.join(DIRECTORIES);
    let directory = path
        .strip_prefix(&directories)
        .ok()
        .and_then(|rest| rest.components().next())
        .filter(|_| folder.starts_with(&directories) && folder != directories)
        .map(|name| directories.join(name));
    Some(directory.unwrap_or_else(|| cwd.to_owned()))
}

/// The programs of `server` on this machine, on `PATH` as Cox has it, what
/// Cox gets of it on this platform, and which runs, as the human chose.
/// No program was asked its version (see [`Binary::versioned`]). It reads
/// the folders of the `PATH` and `settings.json`, so it is not for where
/// the window draws.
#[must_use]
pub fn binary(server: &Server) -> Binary {
    let path = std::env::var_os("PATH").unwrap_or_default();
    let choice = binaries::chosen(Kind::Server, &server.name);
    binary_on(server, &path, choice.as_ref())
}

/// The programs of `server` on `path`, a `PATH`, what Cox gets of it, and
/// which runs, with `choice` as what the human chose.
fn binary_on(server: &Server, path: &OsStr, choice: Option<&Choice>) -> Binary {
    let managed =
        server
            .got_on(&download::platform())
            .map_or(Managed::None, |got| {
                let version = got.version().to_owned();
                let (lsp::servers::Got::GitHub { program, .. }
                | lsp::servers::Got::Go { program, .. }) = got;
                let installed =
                    download::installed_at(Kept::ServerDownloads, &server.name, &version)
                        .map(|folder| folder.join(program));
                Managed::Download { version, installed }
            });
    let here = std::env::current_dir().unwrap_or_default();
    let found = server
        .command
        .first()
        .map_or_default(|program| binaries::programs(program, path, &here));
    Binary::of(found, managed, choice, Prefers::Managed)
}

/// `server`, to start with the program that runs of it (see [`binary`]):
/// the one Cox gets, got first if it is not there yet, or the one the
/// human chose on this machine, or else as its command names it.
///
/// # Errors
///
/// When the program Cox gets cannot be downloaded or installed.
pub fn to_start(server: Server) -> anyhow::Result<Server> {
    let binary = binary(&server);
    started_as(server, &binary)
}

/// `server`, to start with the program `binary` says runs.
fn started_as(mut server: Server, binary: &Binary) -> anyhow::Result<Server> {
    if binary.runs == Runs::Managed {
        return download::server_program(server);
    }
    if let Some(path) = binary.runs.named(&binary.candidates)
        && let Some(program) = server.command.first_mut()
    {
        *program = path.to_string_lossy().into_owned();
    }
    Ok(server)
}

/// Gets the program of `server` now, downloaded or installed as it says
/// for this platform, unless it is there already, in place of the first
/// time a tab needs it. It blocks until the program is there, so it runs
/// on a thread of its own.
///
/// # Errors
///
/// When Cox gets no program of the server on this platform, or it cannot
/// be downloaded or installed.
pub fn install(server: &Server) -> anyhow::Result<()> {
    anyhow::ensure!(
        server.got_on(&download::platform()).is_some(),
        "Cox gets no program of {} on this platform",
        server.name
    );
    download::server_program(server.clone()).map(drop)
}

/// Where the program of a server is, as the settings screen says it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Found {
    /// Downloaded, at this version.
    Downloaded(String),
    /// Downloaded at this version the first time a tab needs it.
    ToDownload(String),
    /// Here: on `PATH`, or where the command says.
    At(PathBuf),
    /// Nowhere: the program the command names is not on `PATH`, or not
    /// where it says.
    Missing(String),
}

impl Found {
    /// Where the program of `server` that runs is (see [`binary`]), on
    /// `PATH` as Cox has it.
    #[must_use]
    pub fn of(server: &Server) -> Self {
        let binary = binary(server);
        match (binary.runs, binary.managed) {
            (Runs::Managed, Managed::Download { version, installed }) => {
                if installed.is_some() {
                    Self::Downloaded(version)
                } else {
                    Self::ToDownload(version)
                }
            }
            (Runs::At(at), _) if at < binary.candidates.len() => {
                Self::At(binary.candidates[at].path.clone())
            }
            _ => Self::Missing(server.command.first().cloned().unwrap_or_default()),
        }
    }
}

/// A project's language server, as the tabs see it.
pub struct LanguageServer {
    server: Server,
    state: State,
    /// What it says it is doing, once it runs.
    status: Status,
    _task: Task<()>,
}

enum State {
    Starting,
    Running(Client),
    /// It could not be started, for the reason given.
    Failed(String),
}

impl LanguageServer {
    /// `server`, which `started` answers once it is ready.
    fn new(
        server: Server,
        started: Pin<Box<dyn Future<Output = Result<Client, Error>> + Send>>,
        cx: &mut Context<Self>,
    ) -> Self {
        let task = cx.spawn(async move |this, cx| {
            let started = cx.background_executor().spawn(started).await;
            let status = started.as_ref().ok().map(Client::status);
            if this
                .update(cx, |this, cx| this.started(started, cx))
                .is_err()
            {
                return;
            }
            let Some(mut status) = status else {
                return;
            };
            // The status changes as the server says, until it stops.
            loop {
                let now = status.borrow_and_update().clone();
                let stopped = now == Status::Stopped;
                if this
                    .update(cx, |this, cx| {
                        this.status = now;
                        cx.notify();
                    })
                    .is_err()
                    || stopped
                    || status.changed().await.is_err()
                {
                    break;
                }
            }
        });
        Self {
            server,
            state: State::Starting,
            status: Status::Ready,
            _task: task,
        }
    }

    fn started(&mut self, started: Result<Client, Error>, cx: &mut Context<Self>) {
        self.state = match started {
            Ok(client) => State::Running(client),
            Err(error) => {
                tracing::warn!("{} did not start: {error}", self.server.name);
                State::Failed(error.to_string())
            }
        };
        cx.notify();
    }

    /// What the server goes by.
    #[must_use]
    pub fn name(&self) -> &str {
        &self.server.name
    }

    /// The language of the file at `path`, as the protocol names it, when
    /// the server knows it.
    #[must_use]
    pub fn language_of(&self, path: &Path) -> Option<&'static str> {
        languages::id_of(path).filter(|language| self.server.knows(language))
    }

    /// The server, once it is ready to be asked, until it stops.
    #[must_use]
    pub fn client(&self) -> Option<&Client> {
        match &self.state {
            State::Running(client) if self.status != Status::Stopped => Some(client),
            State::Running(_) | State::Starting | State::Failed(_) => None,
        }
    }

    /// What the tabs say of the server, if anything: nothing while it is
    /// ready.
    #[must_use]
    pub fn said(&self) -> Option<String> {
        let name = &self.server.name;
        match (&self.state, &self.status) {
            (State::Starting, _) => Some(format!("{name}: starting")),
            (State::Failed(error), _) => Some(format!("{name} did not start: {error}")),
            (State::Running(_), Status::Ready) => None,
            (State::Running(_), Status::Working(work)) => Some(format!("{name}: {work}")),
            (State::Running(_), Status::Stopped) => Some(format!("{name} stopped")),
        }
    }
}

#[cfg(test)]
mod tests {
    use std::fs;

    use super::*;
    use coxd::testing::TempDir;

    #[test]
    fn a_server_works_in_the_directory_of_the_code_it_reads() {
        let scratch = TempDir::new();
        let project = scratch.join("projects").join("cox");
        let cox = project.join(DIRECTORIES).join("cox");
        let notes = project.join(DIRECTORIES).join("notes");
        fs::create_dir_all(cox.join("crates/cox-editor/src")).unwrap();
        fs::create_dir_all(notes.join("tools")).unwrap();
        fs::write(cox.join("Cargo.toml"), "").unwrap();
        fs::write(cox.join("crates/cox-editor/Cargo.toml"), "").unwrap();
        let markers = ["Cargo.toml".to_owned()];
        let root = |path: &Path| root_of(&project, path, &markers).unwrap();

        // The outermost folder of the language, as a Cargo workspace.
        assert_eq!(root(&cox.join("crates/cox-editor/src/lsp.rs")), cox);
        // A directory with no marker is the server's all the same.
        assert_eq!(root(&notes.join("tools/fmt.rs")), notes);
        // What is in the project but not in a directory goes in the project.
        assert_eq!(root(&project.join("scratch.rs")), project);
        // No further out than the project, even when a folder above it is
        // marked.
        fs::write(scratch.join("Cargo.toml"), "").unwrap();
        assert_eq!(root(&notes.join("tools/fmt.rs")), notes);
        // A file out of the project goes to its own outermost folder.
        let elsewhere = scratch.join("elsewhere");
        fs::create_dir_all(&elsewhere).unwrap();
        assert_eq!(root(&elsewhere.join("main.rs")), scratch.path());
    }

    /// Writes a program at `file`, making the folders it is in.
    fn program(file: &Path) {
        use std::os::unix::fs::PermissionsExt as _;
        fs::create_dir_all(file.parent().unwrap()).unwrap();
        fs::write(file, "#!/bin/sh\n").unwrap();
        fs::set_permissions(file, fs::Permissions::from_mode(0o755)).unwrap();
    }

    /// The server `gopls` as a `servers.json` in `scratch` names it,
    /// with `source` as where Cox gets it from, if anywhere.
    fn gopls(scratch: &Path, source: &str) -> Server {
        let file = scratch.join("servers.json");
        let named = format!(
            r#"{{"servers": {{"gopls": {{"command": ["gopls", "serve"], "languages": ["go"]{source}}}}}}}"#
        );
        fs::write(&file, named).unwrap();
        let (servers, left_out) = lsp::Servers::of_files([file.as_path()]);
        assert_eq!(left_out, Vec::<String>::new());
        let server = servers.all().iter().find(|server| server.name == "gopls");
        server.unwrap().clone()
    }

    const FROM_GO: &str = r#", "source": {"go": "example.com/tools/gopls"}, "version": "v1.0.0""#;

    #[test]
    fn a_server_cox_gets_runs_what_cox_gets_unless_the_human_chose_one_on_the_path() {
        coxd::testing::scratch::data();
        let scratch = TempDir::new();
        let (first, second) = (scratch.join("first"), scratch.join("second"));
        program(&first.join("gopls"));
        program(&second.join("gopls"));
        let path = std::env::join_paths([&first, &second]).unwrap();
        let server = gopls(&scratch, FROM_GO);
        let binary = |choice: Option<Choice>| binary_on(&server, &path, choice.as_ref());

        let got = binary(None);
        let paths: Vec<&Path> = (got.candidates.iter())
            .map(|candidate| candidate.path.as_path())
            .collect();
        assert_eq!(paths, [first.join("gopls"), second.join("gopls")]);
        assert_eq!(
            got.managed,
            Managed::Download {
                version: "v1.0.0".to_owned(),
                installed: None
            }
        );
        assert_eq!(got.runs, Runs::Managed);
        assert_eq!(binary(Some(Choice::Managed)).runs, Runs::Managed);

        // The PATH's first runs as the command names it; another, by its
        // path. Neither has Cox get anything.
        let chosen = binary(Some(Choice::At(first.join("gopls"))));
        assert_eq!(chosen.runs, Runs::At(0));
        let started = started_as(server.clone(), &chosen).unwrap();
        assert_eq!(started.command, ["gopls", "serve"]);

        let chosen = binary(Some(Choice::At(second.join("gopls"))));
        assert_eq!(chosen.runs, Runs::At(1));
        let started = started_as(server.clone(), &chosen).unwrap();
        assert_eq!(
            started.command,
            [second.join("gopls").to_str().unwrap(), "serve"]
        );

        // One chosen that is gone gives way to what Cox gets.
        let gone = binary(Some(Choice::At(scratch.join("gone/gopls"))));
        assert_eq!(gone.runs, Runs::Managed);
    }

    #[test]
    fn a_server_cox_gets_nowhere_runs_from_the_path() {
        coxd::testing::scratch::data();
        let scratch = TempDir::new();
        let bin = scratch.join("bin");
        let server = gopls(&scratch, "");
        let missing = binary_on(&server, bin.as_os_str(), None);
        assert_eq!(
            (missing.managed.clone(), missing.runs),
            (Managed::None, Runs::Nothing)
        );
        assert_eq!(
            started_as(server.clone(), &missing).unwrap().command,
            ["gopls", "serve"]
        );
        assert!(install(&server).is_err(), "there is nothing for Cox to get");

        program(&bin.join("gopls"));
        // Cox manages nothing of it, so that choice does not hold.
        let found = binary_on(&server, bin.as_os_str(), Some(&Choice::Managed));
        assert_eq!(found.runs, Runs::At(0));
        assert_eq!(
            started_as(server.clone(), &found).unwrap().command,
            ["gopls", "serve"]
        );
    }

    #[test]
    fn the_choice_kept_for_a_server_is_the_one_its_binary_goes_by() {
        coxd::testing::scratch::data();
        let scratch = TempDir::new();
        let server = gopls(&scratch, FROM_GO);
        assert_eq!(binary(&server).runs, Runs::Managed);
        assert_eq!(Found::of(&server), Found::ToDownload("v1.0.0".to_owned()));

        // `sh` is on every PATH, so it stands for a server installed.
        let sh = Server {
            command: vec!["sh".to_owned()],
            ..server
        };
        let on_path = binary(&sh).candidates[0].path.clone();
        binaries::choose(Kind::Server, "gopls", Some(&Choice::At(on_path.clone()))).unwrap();
        assert_eq!(binary(&sh).runs, Runs::At(0));
        assert_eq!(Found::of(&sh), Found::At(on_path));
        assert_eq!(to_start(sh.clone()).unwrap().command, ["sh"]);

        binaries::choose(Kind::Server, "gopls", None).unwrap();
        assert_eq!(binary(&sh).runs, Runs::Managed);
    }
}
