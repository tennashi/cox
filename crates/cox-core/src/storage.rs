//! Where Cox keeps what lasts across its runs, each kind apart (see
//! [`Kept`]): what the human writes or chooses, at the top; what Cox
//! would lose, as the chats (see [`crate::store`]) and the stage's
//! profile (see `cox_browser::profile`), in `state`; what Cox can make
//! again, in `cache`; what Cox said of each run (see `coxd::host::logs`), in
//! `logs`; and what is there only while Cox runs, in `run`. What one run
//! alone keeps is among the system's temporary files (see [`scratch`]).
//!
//! A Cox being built keeps its own, the way VS Code keeps its data apart
//! from that of a build of its own source: the installed Cox, wherever
//! `cargo xtask install`, Homebrew or the human put it, keeps the human's,
//! and the one being built in `target/` keeps its own beside it, in
//! `cox-data` (see [`being_built`]). A Cox told where to keep it, with
//! `--data`, keeps it there instead, as to run apart from what it kept
//! before, or on what another kept.

pub mod scratch;

use std::cell::RefCell;
use std::ffi::OsString;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::OnceLock;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::SystemTime;

/// Where `cargo xtask install` puts Cox, from the home directory.
const INSTALLED: &str = if cfg!(target_os = "macos") {
    "Applications/Cox.app/Contents/MacOS/Cox"
} else {
    ".local/bin/cox"
};

/// Where Homebrew puts Cox, for everyone on the Mac.
const INSTALLED_BY_HOMEBREW: &str = "/Applications/Cox.app/Contents/MacOS/Cox";

/// The folder a Cox being built keeps what lasts in, beside it.
const BESIDE: &str = "cox-data";

/// The file Cargo writes at the top of each folder it builds into,
/// `target/` or the one `CARGO_TARGET_DIR` names.
const BUILT_BY_CARGO: &str = "CACHEDIR.TAG";

/// Where this Cox was told to keep what lasts, if it was.
static DATA: OnceLock<PathBuf> = OnceLock::new();

thread_local! {
    /// Where what runs on this thread keeps what lasts, in place of
    /// [`DATA`], when it was told.
    static ON_THIS_THREAD: RefCell<Option<PathBuf>> = const { RefCell::new(None) };
}

/// What Cox keeps across its runs.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kept {
    /// What the human sets, as the home and the wiki's folder (see
    /// `coxd::settings`).
    Settings,
    /// The agents the human lists (see `coxd::programs::agents`).
    Agents,
    /// The MCP servers the human lists, with the secrets of each, for
    /// the human alone (see `coxd::programs::mcp`).
    Mcp,
    /// The tokens of the remote MCP servers the human connected, each
    /// for the human alone (see `coxd::programs::mcp`).
    McpGrants,
    /// The language servers the human names, over Cox's (see
    /// `cox::stage::files::servers`).
    Servers,
    /// The folders the sketches of an older Cox worked in, and what it
    /// kept of those discarded. Cox makes none any more, and leaves
    /// these where they are: a chat kept from then still works in its
    /// folder.
    Sketches,
    /// The chats, their conversations and their stages' tabs.
    Chats,
    /// The stage's profile: its cookies, logins and storage.
    Stage,
    /// The ACP Registry, as Cox last fetched it (see `coxd::programs::agents`).
    Registry,
    /// The agents of the registry that Cox downloaded.
    Downloads,
    /// The language servers that Cox downloaded (see
    /// `cox::stage::files::servers`).
    ServerDownloads,
    /// The translations (see `coxd::reading::translate`).
    Translations,
    /// What Cox said of each run.
    Logs,
    /// The socket an agent asks Cox how it stands on (see
    /// `cox::inspect`).
    Inspect,
    /// The socket the window reaches coxd on, which runs the chats (see
    /// `coxd::daemon::process`).
    Daemon,
    /// When each of the human's schedules last ran (see
    /// `coxd::chats::schedule`).
    Schedules,
    /// The pictures, videos and files shown in the conversations, and the
    /// pictures the human handed the chats (see `coxd::kept::media`).
    Media,
    /// The icons the human gave the projects, as the rail draws them (see
    /// `coxd::project::project_icon`).
    Icons,
    /// Which triggers the human turned on or off, and the order they run
    /// in, folder by folder (see `coxd::chats::trigger`).
    Triggers,
    /// How each trigger last ran, folder by folder (see
    /// `coxd::chats::trigger`).
    TriggerRuns,
    /// What a chat last said as its turn ended, folder by folder, for a
    /// trigger to be tried on (see `coxd::chats::trigger::card`).
    LastTurns,
    /// The secret of the link that pairs a phone with the page coxd
    /// serves it (see `coxd::daemon::phone`).
    PhoneToken,
    /// The phones that paired, each by the SHA-256 of the secret its
    /// cookie holds (see `coxd::daemon::phone`).
    PhoneSessions,
    /// The secret the agents' browser tools reach the stage with (see
    /// [`crate::secret::stage`]).
    StageSecret,
    /// The key coxd signs what it pushes to the phones with, which their
    /// browsers' push services know it by (see `coxd::daemon::phone::push`).
    PushKey,
    /// Where coxd pushes to each phone that asked to be told of the
    /// chats (see `coxd::daemon::phone::push`).
    Pushes,
    /// The pages the stage visited (see `cox::stage::page::history`).
    History,
    /// The plans the human dismissed from the Activity page (see
    /// `coxd::chats::activity`).
    DismissedPlans,
    /// The folders the stage's playgrounds build and run their code in,
    /// and the target folder their Rust shares (see
    /// `cox::stage::playground`).
    Playgrounds,
    /// The indexes of the code of the commits the maps were drawn from
    /// (see `coxd::map`).
    Indexes,
    /// The programs Cox installed for the maps: the indexers (see
    /// `coxd::map`), and `ael` and `kcl` (see `coxd::map::ael::tools`).
    IndexerDownloads,
    /// What the indexers build to read the code, kept from one commit to
    /// the next (see `coxd::map`).
    IndexBuilds,
    /// How wide the human made the parts of the window (see
    /// `cox::workspace::widths`).
    Window,
    /// Whether the standing thread's float is open in the window, and
    /// where the human put it (see `cox::float`).
    Float,
    /// What the human folded and opened in the window's list of chats
    /// (see `cox::workspace`).
    ListFolds,
}

impl Kept {
    /// All that Cox keeps.
    pub const ALL: [Self; 35] = [
        Self::Settings,
        Self::Agents,
        Self::Mcp,
        Self::McpGrants,
        Self::Servers,
        Self::Sketches,
        Self::Chats,
        Self::Stage,
        Self::Registry,
        Self::Downloads,
        Self::ServerDownloads,
        Self::Translations,
        Self::Logs,
        Self::Inspect,
        Self::Daemon,
        Self::Schedules,
        Self::Media,
        Self::Icons,
        Self::Triggers,
        Self::TriggerRuns,
        Self::LastTurns,
        Self::PhoneToken,
        Self::PhoneSessions,
        Self::StageSecret,
        Self::PushKey,
        Self::Pushes,
        Self::History,
        Self::DismissedPlans,
        Self::Playgrounds,
        Self::Indexes,
        Self::IndexerDownloads,
        Self::IndexBuilds,
        Self::Window,
        Self::Float,
        Self::ListFolds,
    ];

    /// Where it is kept, from the folder Cox keeps what lasts in.
    #[must_use]
    pub const fn place(self) -> &'static str {
        match self {
            Self::Settings => "settings.json",
            Self::Agents => "agents.json",
            Self::Mcp => "mcp.json",
            Self::McpGrants => "state/mcp",
            Self::Servers => "servers.json",
            Self::Sketches => "sketches",
            Self::Chats => "state/chats.sqlite",
            Self::Stage => "state/stage",
            Self::Registry => "cache/registry.json",
            Self::Downloads => "cache/agents",
            Self::ServerDownloads => "cache/servers",
            Self::Translations => "cache/translations",
            Self::Logs => "logs",
            Self::Inspect => "run/inspect.sock",
            Self::Daemon => "run/coxd.sock",
            Self::Schedules => "state/schedules.json",
            Self::Media => "state/media",
            Self::Icons => "state/icons",
            Self::Triggers => "state/triggers.json",
            Self::TriggerRuns => "state/trigger-runs.json",
            Self::LastTurns => "state/last-turns.json",
            Self::PhoneToken => "state/phone-token",
            Self::PhoneSessions => "state/phone-sessions.json",
            Self::StageSecret => "state/stage-secret",
            Self::PushKey => "state/push-key",
            Self::Pushes => "state/pushes.json",
            Self::History => "state/history.json",
            Self::DismissedPlans => "state/dismissed-plans.json",
            Self::Playgrounds => "cache/playgrounds",
            Self::Indexes => "cache/indexes",
            Self::IndexerDownloads => "cache/indexers",
            Self::IndexBuilds => "cache/index-builds",
            Self::Window => "state/window.json",
            Self::Float => "state/float.json",
            Self::ListFolds => "state/list.json",
        }
    }
}

/// Keeps what lasts in `directory` from now on, for the rest of the
/// process, in place of where this Cox keeps it from the place it runs
/// from. Only the first call counts.
pub fn keep_in(directory: &Path) {
    let directory = std::env::current_dir().map_or_else(
        |_| directory.to_owned(),
        |here| named_from(directory, &here),
    );
    let _ = DATA.set(directory);
}

/// `path` as it is named from `here`, an absolute folder, when it is
/// relative, with no `.` or `..` left in it, read as written: it then
/// names the same once `here` is gone, as the folder Cox was started in
/// may be (see `coxd::programs::process::run_in_root`).
#[must_use]
pub fn named_from(path: &Path, here: &Path) -> PathBuf {
    use std::path::Component;
    let mut named = PathBuf::new();
    for component in here.join(path).components() {
        match component {
            Component::CurDir => {}
            Component::ParentDir => {
                named.pop();
            }
            other => named.push(other),
        }
    }
    named
}

/// Keeps what lasts in `directory` for what runs on this thread, and on
/// the thread of each daemon it starts, in place of where the process
/// keeps it, or, with `None`, goes back to that. A test runs on a thread
/// of its own, beside others in one process, each with its own.
pub fn keep_on_this_thread(directory: Option<PathBuf>) {
    ON_THIS_THREAD.with_borrow_mut(|kept| *kept = directory);
}

/// Where what runs on this thread was told to keep what lasts, if it was.
#[must_use]
pub fn kept_on_this_thread() -> Option<PathBuf> {
    ON_THIS_THREAD.with_borrow(Clone::clone)
}

/// The folder this Cox keeps what lasts in, or `None` when it cannot
/// tell where it runs from.
#[must_use]
pub fn root() -> Option<PathBuf> {
    if let Some(data) = kept_on_this_thread() {
        return Some(data);
    }
    if let Some(data) = DATA.get() {
        return Some(data.clone());
    }
    let (exe, home) = where_this_runs()?;
    root_at(
        &exe,
        home.as_deref(),
        being_built(&exe),
        std::env::var_os("XDG_DATA_HOME"),
    )
}

/// Whether this is an installed Cox, keeping what lasts in the human's
/// own data folder: not one being built, nor one told where to keep it,
/// as a test or `cargo xtask run` tells it. Only an installed Cox reaches
/// beyond its data folder, as to the phone.
#[must_use]
pub fn installed() -> bool {
    if kept_on_this_thread().is_some() || DATA.get().is_some() {
        return false;
    }
    where_this_runs().is_some_and(|(exe, home)| {
        home.is_some_and(|home| installed_at(&exe, &home, being_built(&exe)))
    })
}

/// This Cox's executable, and the human's home, without links, so the
/// installed Cox is found however it was run.
fn where_this_runs() -> Option<(PathBuf, Option<PathBuf>)> {
    let exe = std::env::current_exe().and_then(fs::canonicalize).ok()?;
    let home = crate::home::home().map(|home| fs::canonicalize(&home).unwrap_or(home));
    Some((exe, home))
}

/// Whether the Cox at `exe` is one being built, which keeps its own data:
/// one built to try, with the checks a release leaves out, wherever it
/// is, or one in a folder Cargo builds into. A Cox wrongly taken as being
/// built only keeps its data beside it; one wrongly taken as installed
/// would write the human's chats as a version the installed Cox cannot
/// read, so what cannot be told is taken as being built.
fn being_built(exe: &Path) -> bool {
    cfg!(debug_assertions)
        || exe
            .ancestors()
            .skip(1)
            .any(|folder| folder.join(BUILT_BY_CARGO).is_file())
}

/// Whether the Cox at `exe` is installed: where `cargo xtask install` or
/// Homebrew puts it, or, unless it is `built`, anywhere else, as where
/// `brew --appdir` or a package puts it.
fn installed_at(exe: &Path, home: &Path, built: bool) -> bool {
    !built
        || exe == home.join(INSTALLED)
        || (cfg!(target_os = "macos") && exe == Path::new(INSTALLED_BY_HOMEBREW))
}

/// Where this Cox keeps `kept`, making the folder it is in, or `None`
/// when it cannot tell where it runs from.
#[must_use]
pub fn path(kept: Kept) -> Option<PathBuf> {
    let path = root()?.join(kept.place());
    if let Some(folder) = path.parent() {
        // A file there that cannot be made says why where it is used.
        let _ = make_for_the_human_alone(folder);
    }
    Some(path)
}

/// What lets anyone but the human at a file or into a folder.
const OTHERS: u32 = 0o077;

/// Makes `folder`, and each folder it is in that is not there yet, for
/// the human alone to enter, whatever the system would let others do in
/// a folder made there.
fn make_for_the_human_alone(folder: &Path) -> std::io::Result<()> {
    use std::os::unix::fs::DirBuilderExt as _;

    fs::DirBuilder::new()
        .recursive(true)
        .mode(0o700)
        .create(folder)
}

/// Makes the folder this Cox keeps what lasts in the human's alone to
/// enter, when others may, as one a Cox before this made as the system
/// makes any folder: what is kept in it, as what each chat said last, the
/// pages the stage went to, and the sockets Cox is told on, is then out
/// of their reach, whatever each file there lets them do. coxd and the
/// window each do so as they start.
pub fn close_to_others() {
    if let Some(root) = root() {
        close_to_others_at(&root);
    }
}

/// Makes the folder `root` the human's alone to enter, as
/// [`close_to_others`] says, making it if it is not there.
fn close_to_others_at(root: &Path) {
    use std::os::unix::fs::PermissionsExt as _;

    let closed = make_for_the_human_alone(root).and_then(|()| {
        let mut permissions = fs::metadata(root)?.permissions();
        if permissions.mode() & OTHERS == 0 {
            return Ok(());
        }
        permissions.set_mode(permissions.mode() & !OTHERS);
        fs::set_permissions(root, permissions)
    });
    if let Err(error) = closed {
        tracing::warn!("{} stays open to others: {error}", root.display());
    }
}

/// What Cox keeps by the paths of folders, or of files in them, outside
/// its database: how the triggers of each folder are arranged and last
/// ran, what a chat of each said last as its turn ended, and when each
/// schedule last ran, by its file.
const BY_FOLDER: [Kept; 4] = [
    Kept::Triggers,
    Kept::TriggerRuns,
    Kept::LastTurns,
    Kept::Schedules,
];

/// Makes what Cox keeps by the paths of a folder that moved, as `moved`
/// says, outside its database, name where it is now, so that its
/// triggers stay arranged as they were, and its schedules know when
/// they last ran.
///
/// # Errors
///
/// When a file of it cannot be read or written, saying which.
pub fn moved(moved: crate::folder::moved::Moved<'_>) -> Result<(), String> {
    let mut failed = Vec::new();
    for kept in BY_FOLDER {
        if let Some(path) = path(kept)
            && let Err(error) = move_in(&path, moved)
        {
            failed.push(error);
        }
    }
    if failed.is_empty() {
        Ok(())
    } else {
        Err(failed.join("; "))
    }
}

/// Makes the JSON file at `path`, if there is one, name where a folder
/// moved, as `moved` says.
fn move_in(path: &Path, moved: crate::folder::moved::Moved<'_>) -> Result<(), String> {
    let text = match fs::read_to_string(path) {
        Ok(text) => text,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(()),
        Err(error) => return Err(format!("cannot read {}: {error}", path.display())),
    };
    let mut value: serde_json::Value = serde_json::from_str(&text)
        .map_err(|error| format!("cannot read {}: {error}", path.display()))?;
    if !moved.json(&mut value) {
        return Ok(());
    }
    write_json(path, &value).map_err(|error| format!("cannot write {}: {error}", path.display()))
}

/// Writes `contents` to the file at `path` whole, making its folder if
/// need be: to a file of this write's own beside it first, then put in
/// its place, so that another process reading it meanwhile, as coxd reads
/// which triggers the window turned on, reads it as it was or as it is
/// now, and never part of each. A file in the folder Cox keeps what lasts
/// in is the human's alone; one anywhere else, as a page of the wiki, is
/// whose the system makes any file there.
///
/// # Errors
///
/// When the file beside it cannot be written, or put in its place.
pub fn write_whole(path: &Path, contents: impl AsRef<[u8]>) -> std::io::Result<()> {
    let kept_here = root().is_some_and(|root| path.starts_with(root));
    let mode = if kept_here { 0o600 } else { 0o666 };
    write_whole_as(path, contents.as_ref(), mode)
}

/// Writes `value` to the file at `path` whole, as [`write_whole`] does,
/// as JSON a human can read, ending in a newline.
///
/// # Errors
///
/// When `value` is no JSON, or it cannot be written.
pub fn write_json(path: &Path, value: &impl serde::Serialize) -> std::io::Result<()> {
    let mut text = serde_json::to_string_pretty(value).map_err(std::io::Error::other)?;
    text.push('\n');
    write_whole(path, text)
}

/// Keeps `bytes` in `file` whole, as [`write_whole`] does, for the human
/// alone: none but the human may read it, even while it is written.
///
/// # Errors
///
/// When it cannot be written.
pub fn keep_secret(file: &Path, bytes: &[u8]) -> std::io::Result<()> {
    write_whole_as(file, bytes, 0o600)
}

/// Makes `file`, which may hold a secret the human wrote in it, the
/// human's alone, when others may read it.
pub fn tighten(file: &Path) {
    use std::os::unix::fs::PermissionsExt as _;

    let Ok(metadata) = fs::metadata(file) else {
        return;
    };
    let mut permissions = metadata.permissions();
    if permissions.mode() & OTHERS == 0 {
        return;
    }
    permissions.set_mode(0o600);
    if let Err(error) = fs::set_permissions(file, permissions) {
        tracing::warn!("{} stays readable by others: {error}", file.display());
    }
}

fn write_whole_as(path: &Path, contents: &[u8], mode: u32) -> std::io::Result<()> {
    use std::io::Write as _;
    use std::os::unix::fs::OpenOptionsExt as _;

    static NEXT: AtomicU64 = AtomicU64::new(0);
    if let Some(folder) = path.parent() {
        fs::create_dir_all(folder)?;
    }
    let mut part = path.as_os_str().to_owned();
    part.push(format!(
        ".{}-{}.part",
        std::process::id(),
        NEXT.fetch_add(1, Ordering::Relaxed)
    ));
    let part = PathBuf::from(part);
    // One a Cox that crashed left, by a process id used again.
    let _ = fs::remove_file(&part);
    let written = fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .mode(mode)
        .open(&part)
        .and_then(|mut file| file.write_all(contents))
        .and_then(|()| fs::rename(&part, path));
    if written.is_err() {
        let _ = fs::remove_file(&part);
    }
    written
}

/// Where the Cox at `exe` keeps what lasts. The installed one (see
/// [`installed_at`]) keeps it in `~/Library/Application Support/Cox` on
/// macOS, and in `$XDG_DATA_HOME/cox`, by default `~/.local/share/cox`,
/// elsewhere. One that is `built`, or has no home, keeps it in `cox-data`
/// beside it, or beside its app on macOS, which `cargo xtask bundle`
/// makes anew each time.
fn root_at(
    exe: &Path,
    home: Option<&Path>,
    built: bool,
    xdg_data_home: Option<OsString>,
) -> Option<PathBuf> {
    let Some(home) = home.filter(|home| installed_at(exe, home, built)) else {
        return Some(outside_app(exe)?.join(BESIDE));
    };
    Some(if cfg!(target_os = "macos") {
        home.join("Library/Application Support/Cox")
    } else {
        // The XDG spec says to ignore a relative path.
        match xdg_data_home.map(PathBuf::from) {
            Some(path) if path.is_absolute() => path.join("cox"),
            _ => home.join(".local/share/cox"),
        }
    })
}

/// The directory that holds `exe`, or the app `exe` is in, as in
/// `Cox.app/Contents/MacOS/Cox`.
fn outside_app(exe: &Path) -> Option<&Path> {
    let directory = exe.parent()?;
    match directory.parent().and_then(Path::parent) {
        Some(app) if app.extension().is_some_and(|extension| extension == "app") => app.parent(),
        _ => Some(directory),
    }
}

/// How many bytes the file at `path`, or every file under the folder
/// there, takes on disk: none for what is not there. A link is counted
/// as itself, not as what it names.
#[must_use]
pub fn size_on_disk(path: &Path) -> u64 {
    use std::os::unix::fs::MetadataExt as _;
    let Ok(metadata) = fs::symlink_metadata(path) else {
        return 0;
    };
    let own = metadata.blocks() * 512;
    if !metadata.is_dir() {
        return own;
    }
    let inside: u64 = fs::read_dir(path)
        .into_iter()
        .flatten()
        .filter_map(Result::ok)
        .map(|entry| size_on_disk(&entry.path()))
        .sum();
    own + inside
}

/// When a file last changed, and how long it was, as a tab, or coxd
/// following the settings, last read it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Stamp {
    modified: SystemTime,
    len: u64,
}

impl Stamp {
    /// When the file at `path` last changed, and how long it is.
    ///
    /// # Errors
    ///
    /// When the file cannot be looked at, as when there is none.
    pub fn of(path: &Path) -> std::io::Result<Self> {
        let metadata = std::fs::metadata(path)?;
        Ok(Self {
            modified: metadata.modified()?,
            len: metadata.len(),
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use tempfile::TempDir;

    fn now(root: Option<PathBuf>, kept: Kept) -> PathBuf {
        root.unwrap().join(kept.place())
    }

    #[test]
    fn a_file_kept_by_folder_names_where_the_folder_moved() {
        let dir = TempDir::new().unwrap();
        let file = dir.path().join("triggers.json");
        fs::write(
            &file,
            r#"{"/work/app": {"off": ["/work/app/triggers/ci.md"]}, "/work/b": {}}"#,
        )
        .unwrap();
        let moved = crate::folder::moved::Moved {
            from: Path::new("/work/app"),
            to: Path::new("/src/app"),
        };
        move_in(&file, moved).unwrap();
        let now: serde_json::Value =
            serde_json::from_str(&fs::read_to_string(&file).unwrap()).unwrap();
        assert_eq!(
            now,
            serde_json::json!({"/src/app": {"off": ["/src/app/triggers/ci.md"]}, "/work/b": {}})
        );
        // A file that is not there is left so.
        move_in(&dir.path().join("none.json"), moved).unwrap();
        assert!(!dir.path().join("none.json").exists());
    }

    #[test]
    fn a_cox_being_built_keeps_its_own_beside_it() {
        let home = Some(Path::new("/h"));
        let built = Path::new("/src/cox/target/debug/cox");
        assert_eq!(
            now(root_at(built, home, true, None), Kept::Stage),
            PathBuf::from("/src/cox/target/debug/cox-data/state/stage")
        );
        assert_eq!(
            now(
                root_at(
                    Path::new("/src/cox/target/debug/Cox.app/Contents/MacOS/Cox"),
                    home,
                    true,
                    None
                ),
                Kept::Chats
            ),
            PathBuf::from("/src/cox/target/debug/cox-data/state/chats.sqlite")
        );
        assert_eq!(
            now(root_at(built, None, true, None), Kept::Settings),
            PathBuf::from("/src/cox/target/debug/cox-data/settings.json")
        );
    }

    #[test]
    fn a_cox_put_anywhere_but_where_cargo_builds_keeps_the_humans() {
        let home = Path::new("/h");
        let kept_as_installed = |exe: &str| {
            root_at(Path::new(exe), Some(home), false, None)
                == root_at(&home.join(INSTALLED), Some(home), false, None)
        };
        // Where `brew --appdir` and a package put it.
        assert!(kept_as_installed("/h/Apps/Cox.app/Contents/MacOS/Cox"));
        assert!(kept_as_installed("/usr/bin/cox"));
        // No home to keep it in.
        assert_eq!(
            root_at(Path::new("/usr/bin/cox"), None, false, None),
            Some(PathBuf::from("/usr/bin/cox-data"))
        );
    }

    #[test]
    fn a_cox_in_a_folder_cargo_builds_into_is_being_built() {
        let dir = TempDir::new().unwrap();
        let target = dir.path().join("out");
        let exe = target.join("release/Cox.app/Contents/MacOS/Cox");
        // One built to try is being built wherever it is.
        assert_eq!(being_built(&exe), cfg!(debug_assertions));
        fs::create_dir_all(&target).unwrap();
        fs::write(target.join(BUILT_BY_CARGO), "").unwrap();
        assert!(being_built(&exe));
        assert!(being_built(&target.join("release/cox")));
    }

    #[cfg(target_os = "macos")]
    #[test]
    fn the_installed_cox_keeps_its_own_in_application_support() {
        let root = || {
            root_at(
                Path::new("/Users/h/Applications/Cox.app/Contents/MacOS/Cox"),
                Some(Path::new("/Users/h")),
                true,
                Some("/x".into()),
            )
        };
        assert_eq!(
            now(root(), Kept::Stage),
            PathBuf::from("/Users/h/Library/Application Support/Cox/state/stage")
        );
    }

    #[cfg(target_os = "macos")]
    #[test]
    fn the_cox_homebrew_installed_keeps_the_same_as_the_one_built_and_installed() {
        let home = Some(Path::new("/Users/h"));
        assert_eq!(
            now(
                root_at(
                    Path::new("/Applications/Cox.app/Contents/MacOS/Cox"),
                    home,
                    true,
                    None
                ),
                Kept::Stage
            ),
            now(
                root_at(
                    Path::new("/Users/h/Applications/Cox.app/Contents/MacOS/Cox"),
                    home,
                    true,
                    None
                ),
                Kept::Stage
            ),
        );
    }

    #[cfg(not(target_os = "macos"))]
    #[test]
    fn the_installed_cox_keeps_its_own_in_the_xdg_data_directory() {
        let installed = Path::new("/home/h/.local/bin/cox");
        let home = Some(Path::new("/home/h"));
        assert_eq!(
            now(
                root_at(installed, home, true, Some("/data".into())),
                Kept::Stage
            ),
            PathBuf::from("/data/cox/state/stage")
        );
        assert_eq!(
            now(
                root_at(installed, home, true, Some("data".into())),
                Kept::Stage
            ),
            PathBuf::from("/home/h/.local/share/cox/state/stage")
        );
        assert_eq!(
            now(root_at(installed, home, true, None), Kept::Registry),
            PathBuf::from("/home/h/.local/share/cox/cache/registry.json")
        );
    }

    #[test]
    fn what_cox_keeps_is_the_humans_alone_whatever_the_system_lets_others_do() {
        use std::os::unix::fs::PermissionsExt as _;
        let mode = |path: &Path| fs::metadata(path).unwrap().permissions().mode() & 0o777;
        let dir = TempDir::new().unwrap();
        let root = dir.path().join("data");
        keep_on_this_thread(Some(root.clone()));

        let turns = path(Kept::LastTurns).unwrap();
        write_json(&turns, &serde_json::json!({"said": "last"})).unwrap();
        let elsewhere = dir.path().join("wiki/page.md");
        write_whole(&elsewhere, "a page").unwrap();
        keep_on_this_thread(None);

        assert_eq!(mode(&root), 0o700);
        assert_eq!(mode(turns.parent().unwrap()), 0o700);
        assert_eq!(mode(&turns), 0o600);
        // As the system makes any file, which this test does not set.
        assert_ne!(mode(&elsewhere) & 0o600, 0);
        assert_eq!(mode(&elsewhere) & 0o111, 0);
    }

    #[test]
    fn a_folder_a_cox_before_left_open_is_closed_to_others() {
        use std::os::unix::fs::PermissionsExt as _;
        let mode = |path: &Path| fs::metadata(path).unwrap().permissions().mode() & 0o777;
        let dir = TempDir::new().unwrap();
        let root = dir.path().join("data");
        fs::create_dir(&root).unwrap();
        fs::set_permissions(&root, fs::Permissions::from_mode(0o755)).unwrap();

        close_to_others_at(&root);
        assert_eq!(mode(&root), 0o700);

        // One the human closed further stays as they left it.
        fs::set_permissions(&root, fs::Permissions::from_mode(0o500)).unwrap();
        close_to_others_at(&root);
        assert_eq!(mode(&root), 0o500);
        fs::set_permissions(&root, fs::Permissions::from_mode(0o700)).unwrap();

        // One that is not there yet is made closed.
        let new = dir.path().join("deep/data");
        close_to_others_at(&new);
        assert_eq!(mode(&new), 0o700);
    }

    #[test]
    fn a_file_written_whole_is_read_as_it_was_or_as_it_is_now() {
        use std::sync::atomic::AtomicBool;

        let dir = TempDir::new().unwrap();
        let file = dir.path().join("deep/agents.json");
        let was = "was".repeat(1 << 18);
        let one = "one".repeat(1 << 18);
        let other = "other".repeat(1 << 18);
        write_whole(&file, &was).unwrap();
        let written = AtomicBool::new(false);
        std::thread::scope(|scope| {
            let reader = scope.spawn(|| {
                let mut reads = 0;
                while !written.load(Ordering::Relaxed) || reads == 0 {
                    let read = fs::read_to_string(&file).unwrap();
                    assert!(
                        read == was || read == one || read == other,
                        "read {} bytes that are part of each",
                        read.len()
                    );
                    reads += 1;
                }
            });
            let file = &file;
            let writers = [&one, &other]
                .map(|text| scope.spawn(move || (0..20).try_for_each(|_| write_whole(file, text))));
            let ends = writers.map(|writer| writer.join().unwrap());
            written.store(true, Ordering::Relaxed);
            reader.join().unwrap();
            for end in ends {
                end.unwrap();
            }
        });
        let now = fs::read_to_string(&file).unwrap();
        assert!(now == one || now == other);
        let left: Vec<_> = fs::read_dir(dir.path().join("deep")).unwrap().collect();
        assert_eq!(left.len(), 1, "no file of a write is left beside it");
    }

    #[test]
    fn a_secret_is_kept_for_the_human_alone() {
        use std::os::unix::fs::PermissionsExt as _;

        let dir = TempDir::new().unwrap();
        let file = dir.path().join("phone-token");
        fs::write(&file, "old").unwrap();
        fs::set_permissions(&file, fs::Permissions::from_mode(0o644)).unwrap();
        keep_secret(&file, b"new").unwrap();
        assert_eq!(fs::read_to_string(&file).unwrap(), "new");
        assert_eq!(
            fs::metadata(&file).unwrap().permissions().mode() & 0o777,
            0o600
        );
    }

    #[test]
    fn json_is_written_as_a_human_reads_it() {
        let dir = TempDir::new().unwrap();
        let file = dir.path().join("schedules.json");
        write_json(&file, &serde_json::json!({"daily": "2026-11-14T00:00:00Z"})).unwrap();
        assert_eq!(
            fs::read_to_string(&file).unwrap(),
            "{\n  \"daily\": \"2026-11-14T00:00:00Z\"\n}\n"
        );
    }
}
