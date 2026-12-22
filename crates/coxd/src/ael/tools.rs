//! The two programs an AEL repository is read with: `ael`, which reads
//! the entities of `.ael/`, and `kcl`, which reads what Cox inserts
//! beside them. Each is the one an environment variable names, as a test
//! does, or the one on `PATH` or where Homebrew and the human's own
//! installs put programs, or else the release pinned here, which Cox
//! downloads once, checks by its SHA-256 and keeps with the maps'
//! indexers (see [`crate::agents::download`]).

use std::ffi::OsString;
use std::path::{Path, PathBuf};

use crate::agents::check;
use crate::agents::download::{self, Download};
use crate::storage::Kept;

/// A program Cox reads an AEL repository with.
struct Program {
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

const AEL: Program = Program {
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

const KCL: Program = Program {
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

/// The folders programs are looked for in after `PATH`: Cox started
/// from the Dock has none of the shell's.
const BESIDE_PATH: [&str; 4] = [
    "/opt/homebrew/bin",
    "/usr/local/bin",
    "/home/linuxbrew/.linuxbrew/bin",
    "/usr/bin",
];

/// The folders, from the human's own, their installs put programs in.
const OWN: [&str; 3] = [".local/bin", ".cargo/bin", "go/bin"];

/// The two programs, found.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Tools {
    pub ael: PathBuf,
    /// None when nothing is to be read with it.
    pub kcl: Option<PathBuf>,
    /// Where `kcl` keeps its packages and its library, in place of the
    /// human's own folder, when Cox has where to keep what lasts.
    pub kcl_home: Option<PathBuf>,
}

#[cfg(test)]
thread_local! {
    /// The programs a test reads with, on its thread.
    static ON_THIS_THREAD: std::cell::RefCell<Option<Tools>> = const { std::cell::RefCell::new(None) };
}

/// Reads with `tools` on this thread from now on, or as outside a test
/// again for `None`.
#[cfg(test)]
pub(crate) fn on_this_thread(tools: Option<Tools>) {
    ON_THIS_THREAD.with(|kept| *kept.borrow_mut() = tools);
}

impl Tools {
    /// `ael`, and `kcl` too when `inserted` says a repository has what
    /// only it reads, downloading what is found nowhere.
    ///
    /// # Errors
    ///
    /// Why one is not there and could not be downloaded.
    pub fn found(inserted: bool) -> Result<Self, String> {
        #[cfg(test)]
        if let Some(tools) = ON_THIS_THREAD.with(|kept| kept.borrow().clone()) {
            return Ok(tools);
        }
        let path = searched(
            std::env::var_os("PATH"),
            std::env::var_os("HOME").map(PathBuf::from).as_deref(),
        );
        Ok(Self {
            ael: AEL.found(&path)?,
            kcl: inserted.then(|| KCL.found(&path)).transpose()?,
            kcl_home: crate::storage::path(Kept::IndexerDownloads)
                .map(|kept| kept.join("kcl").join("home")),
        })
    }
}

/// `path` with the folders programs are looked for in after it, those of
/// `home` among them.
fn searched(path: Option<OsString>, home: Option<&Path>) -> OsString {
    let mut folders: Vec<PathBuf> =
        (path.as_deref()).map_or_else(Vec::new, |path| std::env::split_paths(path).collect());
    folders.extend(BESIDE_PATH.iter().map(PathBuf::from));
    folders.extend(
        home.into_iter()
            .flat_map(|home| OWN.map(|own| home.join(own))),
    );
    std::env::join_paths(folders).unwrap_or_else(|_| path.unwrap_or_default())
}

impl Program {
    /// The program: the one its variable names, the one on `path`, or
    /// the pinned release, downloaded first if it is not kept yet.
    fn found(&self, path: &std::ffi::OsStr) -> Result<PathBuf, String> {
        if let Some(named) = std::env::var_os(self.named_by).filter(|named| !named.is_empty()) {
            return Ok(PathBuf::from(named));
        }
        if let Some(found) = check::find(self.name, Some(path), Path::new("/")) {
            return Ok(found);
        }
        if let Some(folder) =
            download::installed_at(Kept::IndexerDownloads, self.name, self.version)
        {
            return Ok(folder.join(self.name));
        }
        let told = |note: String| tracing::info!(program = self.name, "{note}");
        let from = self.download(&download::platform())?;
        let folder = download::installed(Kept::IndexerDownloads, self.name, &from, &told);
        let folder = folder.map_err(|error| {
            format!(
                "`{}` is not on Cox's PATH, and its download failed: {error:#}. Install it, or \
                 name it in {}",
                self.name, self.named_by
            )
        })?;
        Ok(folder.join(self.name))
    }

    /// Where the pinned release is downloaded from for `platform`.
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
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_release_is_pinned_for_each_platform_cox_runs_on() {
        for program in [&AEL, &KCL] {
            for platform in [
                "darwin-aarch64",
                "darwin-x86_64",
                "linux-x86_64",
                "linux-aarch64",
            ] {
                let from = program.download(platform).unwrap();
                assert_eq!(from.version, program.version);
                assert!(
                    from.archive.starts_with(program.releases),
                    "{}",
                    from.archive
                );
                assert!(from.archive.contains(program.version), "{}", from.archive);
                assert_eq!(from.sha256.len(), 64);
            }
            let why = program.download("windows-x86_64").unwrap_err();
            assert!(why.contains(program.named_by), "{why}");
        }
    }

    #[test]
    fn programs_are_looked_for_beside_path_and_in_the_humans_own_folders() {
        let path = searched(Some("/a:/b".into()), Some(Path::new("/home/h")));
        let folders: Vec<PathBuf> = std::env::split_paths(&path).collect();
        assert_eq!(folders[..2], [PathBuf::from("/a"), PathBuf::from("/b")]);
        assert!(folders.contains(&PathBuf::from("/opt/homebrew/bin")));
        assert!(folders.contains(&PathBuf::from("/home/h/.local/bin")));
    }
}
