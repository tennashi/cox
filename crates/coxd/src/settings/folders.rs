//! The folders Cox reads and keeps things in: the home its own chats
//! work in, and those in it that `settings.json` may name elsewhere (see
//! [`Folder`]).

use std::path::{Path, PathBuf};

use anyhow::Context as _;
use cox_core::storage::Kept;
use serde_json::Value;

use super::Saved;
use super::file::keep_in;

/// The folder Cox's own chats work in, in the home directory, unless
/// the human chose another.
pub const HOME: &str = "cox";

/// The folder of Cox's home the projects are in, each in a folder of
/// its own.
pub const PROJECTS: &str = "projects";

/// The folder of a project's directories, in its own.
pub const DIRECTORIES: &str = "directories";

/// Where Cox's own chats work: `home`, or `~/cox`, as an absolute
/// path, which the agent needs.
#[must_use]
pub fn home_for_chats(home: Option<PathBuf>) -> PathBuf {
    home_for_chats_of(home, cox_core::home::home())
}

/// Where Cox's own chats work as [`home_for_chats`] says, for a human
/// whose home directory is `user`, or, with none, in the system's
/// temporary files.
#[must_use]
pub fn home_for_chats_of(home: Option<PathBuf>, user: Option<PathBuf>) -> PathBuf {
    let home = home.unwrap_or_else(|| user.unwrap_or_else(std::env::temp_dir).join(HOME));
    std::path::absolute(&home).unwrap_or(home)
}

/// A folder the human keeps their own in, which `settings.json` names,
/// as a folder of their dotfiles or a vault of their notes, or else Cox
/// keeps in the home the settings set, as `~/cox/workflow`, where the
/// human sees it, and every Cox of theirs finds it, wherever it keeps
/// what lasts; but `--home` is for its run, and does not move it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Folder {
    /// How the human works with Cox, whatever the project: its `COX.md`
    /// is what every chat's agent is told first (see
    /// [`crate::agent::instructions`]), and the rest what Cox says in
    /// their place (see [`crate::chats::workflow`]).
    Workflow,
    /// The human's wiki, where the agents keep what they learned (see
    /// [`crate::kept::wiki`]).
    Wiki,
}

impl Folder {
    /// The folders, in the order the settings screen shows them.
    pub const ALL: [Self; 2] = [Self::Workflow, Self::Wiki];

    /// Its key in `settings.json`, and its name in the home.
    #[must_use]
    pub const fn key(self) -> &'static str {
        match self {
            Self::Workflow => "workflow",
            Self::Wiki => "wiki",
        }
    }

    fn named(self, saved: &Saved) -> Option<PathBuf> {
        match self {
            Self::Workflow => saved.workflow.clone(),
            Self::Wiki => saved.wiki.clone(),
        }
    }

    /// Where it is: what the settings name, or else the home's (see
    /// [`Self::in_home`]).
    #[must_use]
    pub fn path(self) -> PathBuf {
        let saved = Saved::read();
        self.named(&saved)
            .unwrap_or_else(|| self.in_home_of(saved.home))
    }

    /// Where it is when the settings name none: in the home.
    #[must_use]
    pub fn in_home(self) -> PathBuf {
        self.in_home_of(Saved::read().home)
    }

    fn in_home_of(self, home: Option<PathBuf>) -> PathBuf {
        home_for_chats(home).join(self.key())
    }
}

/// The folder where the human keeps how they work with Cox, whatever the
/// project (see [`Folder::Workflow`]).
#[must_use]
pub fn workflow() -> PathBuf {
    Folder::Workflow.path()
}

/// The folder of the human's wiki (see [`Folder::Wiki`]).
#[must_use]
pub fn wiki() -> PathBuf {
    Folder::Wiki.path()
}

/// The folder what the agents read is kept in (see [`crate::kept::raw`]): the
/// one the settings name, or else `raw` in the home.
#[must_use]
pub fn raw() -> PathBuf {
    let saved = Saved::read();
    saved
        .raw
        .unwrap_or_else(|| home_for_chats(saved.home).join(crate::kept::raw::RAW))
}

/// Where what the agents read is kept when the settings name no folder:
/// `raw` in the home.
#[must_use]
pub fn raw_in_home() -> PathBuf {
    home_for_chats(Saved::read().home).join(crate::kept::raw::RAW)
}

/// The folder whose pages Cox hosts (see [`crate::host::hosting`]): `pages` in
/// the home. No setting moves it alone.
#[must_use]
pub fn pages() -> PathBuf {
    home_for_chats(Saved::read().home).join(crate::host::hosting::PAGES)
}

/// Keeps `home` as where Cox's own chats work, in this Cox's
/// `settings.json`.
///
/// # Errors
///
/// When Cox has no place to keep it, the path is not UTF-8, or the file
/// cannot be read as settings or written.
pub fn keep_home(home: &Path) -> anyhow::Result<()> {
    let file = cox_core::storage::path(Kept::Settings)
        .context("there is no place to keep the settings")?;
    keep_home_in(&file, home)
}

/// Keeps `home` in `file`, leaving the rest of what it holds as it was.
fn keep_home_in(file: &Path, home: &Path) -> anyhow::Result<()> {
    let home = home
        .to_str()
        .context("the folder's path is not UTF-8, which settings.json holds")?;
    keep_in(file, "home", Some(Value::String(home.to_owned())))
}

/// The folder `text` names, as the human types it on the settings screen:
/// a whole path, or one from the home directory `user` that starts with
/// `~`. A folder that is not there yet is made when a chat first works in
/// it.
///
/// # Errors
///
/// What is wrong with `text`, for the human to read, when it names no
/// folder.
pub fn folder_of(text: &str, user: Option<&Path>) -> Result<PathBuf, &'static str> {
    let text = text.trim();
    if text.is_empty() {
        return Err("Give the folder's path.");
    }
    let path = cox_core::home::expanded_in(text, user)
        .ok_or("There is no home directory for ~ to stand for.")?;
    if !path.is_absolute() {
        return Err("Give the whole path, from / or from ~.");
    }
    if path.exists() && !path.is_dir() {
        return Err("That is a file, not a folder.");
    }
    Ok(path)
}

#[cfg(test)]
mod tests {
    use std::path::{Path, PathBuf};

    use super::{folder_of, keep_home_in};
    use crate::settings::Saved;
    use crate::settings::file::keep_in;
    use crate::testing::TempDir;

    #[test]
    fn the_home_is_read_and_kept_beside_what_else_the_file_holds() {
        let dir = TempDir::new();
        let file = dir.join("settings.json");
        assert_eq!(Saved::read_from(&file), Saved::default());

        keep_home_in(&file, Path::new("/work/one")).unwrap();
        assert_eq!(
            Saved::read_from(&file).home,
            Some(PathBuf::from("/work/one"))
        );

        std::fs::write(&file, r#"{"home": "/work/one", "later": 1}"#).unwrap();
        keep_home_in(&file, Path::new("/work/two")).unwrap();
        let kept: serde_json::Value =
            serde_json::from_slice(&std::fs::read(&file).unwrap()).unwrap();
        assert_eq!(kept["home"], "/work/two");
        assert_eq!(kept["later"], 1);

        keep_in(&file, "agent", Some("Claude".into())).unwrap();
        assert_eq!(Saved::read_from(&file).agent.as_deref(), Some("Claude"));
        keep_in(&file, "agent", None).unwrap();
        assert_eq!(Saved::read_from(&file).agent, None);
        assert_eq!(
            Saved::read_from(&file).home,
            Some(PathBuf::from("/work/two"))
        );
    }

    #[test]
    fn a_folder_is_typed_whole_or_from_the_home_directory() {
        let user = Path::new("/home/me");
        assert_eq!(folder_of("~", Some(user)), Ok(PathBuf::from("/home/me")));
        assert_eq!(
            folder_of(" ~/Work ", Some(user)),
            Ok(PathBuf::from("/home/me/Work"))
        );
        assert_eq!(
            folder_of("/srv/cox", Some(user)),
            Ok(PathBuf::from("/srv/cox"))
        );
        assert!(folder_of("Work", Some(user)).is_err());
        assert!(folder_of("~other/Work", Some(user)).is_err());
        assert!(folder_of("", Some(user)).is_err());
        assert!(folder_of("~/Work", None).is_err());
    }
}
