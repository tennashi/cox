//! The two programs an AEL repository is read with: `ael`, which reads
//! the entities of `.ael/`, and `kcl`, which reads what Cox inserts
//! beside them. Each is the one that runs of it on this machine (see
//! [`crate::programs::tools`]): the one an environment variable names, as a test
//! does, the one the human chose, the one on `PATH` or where Homebrew
//! and the human's own installs put programs, or else the release Cox
//! downloads once and keeps with the maps' indexers.

use std::path::PathBuf;

use crate::host::storage::Kept;
use crate::programs::tools::Tool;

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
        Ok(Self {
            ael: Tool::Ael.program()?,
            kcl: inserted.then(|| Tool::Kcl.program()).transpose()?,
            kcl_home: crate::host::storage::path(Kept::IndexerDownloads)
                .map(|kept| kept.join("kcl").join("home")),
        })
    }
}
