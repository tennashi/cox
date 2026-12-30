//! An AEL specification and the code it is about, as two folders: the
//! one that holds `.ael/`, `.cox/` and the folders of the contracts they
//! declare, and the checkout that globs and the paths of code are from.
//! They are one folder when the repository keeps its own specification.
//!
//! [`crate::contracts::named`] alone makes one, so that no other code decides where
//! a specification is: what reads, checks or writes one asks its
//! [`Workspace`] for the folder.

use std::path::{Path, PathBuf};

/// The folder of a repository that AEL keeps.
pub(crate) const AEL: &str = ".ael";
/// The file that makes a folder an AEL repository's.
pub(super) const MODULE: &str = "kcl.mod";
/// The folder of [`AEL`] that `ael` generates.
pub(crate) const GENERATED: &str = ".gen";
/// The folder of a repository that says what Cox inserts: a KCL package
/// that depends on Cox's own.
pub(crate) const COX: &str = ".cox";
/// The folder of a project's folder that holds the specifications kept
/// there, a folder for each repository.
const FOLDER: &str = "ael";

/// A specification and the checkout it is read against.
#[derive(Clone, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub(crate) struct Workspace {
    spec: PathBuf,
    code: PathBuf,
}

impl Workspace {
    /// The specification `checkout` keeps itself.
    pub fn beside(checkout: &Path) -> Self {
        Self {
            spec: checkout.to_owned(),
            code: checkout.to_owned(),
        }
    }

    /// The specification the project in `project` keeps of `repository`
    /// in its own folder, read against `checkout`.
    pub fn apart(project: &Path, repository: &str, checkout: &Path) -> Self {
        Self {
            spec: folder(project, repository),
            code: checkout.to_owned(),
        }
    }

    /// What its paths start with as the folder `root` names them, when
    /// both its folders are in `root`.
    pub fn shown(&self, root: &Path) -> Option<Shown> {
        let from = |folder: &Path| {
            let within = folder.strip_prefix(root).ok()?.to_str()?;
            Some(match within {
                "" => String::new(),
                within => format!("{within}/"),
            })
        };
        Some(Shown {
            code: from(&self.code)?,
            spec: from(&self.spec)?,
        })
    }

    /// Whether the specification is kept outside the checkout.
    pub fn is_apart(&self) -> bool {
        self.spec != self.code
    }

    /// The folder that holds `.ael/`, `.cox/` and the contracts' folders.
    pub fn spec(&self) -> &Path {
        &self.spec
    }

    /// The checkout that globs and the paths of code are from.
    pub fn code(&self) -> &Path {
        &self.code
    }

    /// Whether there is a specification.
    pub fn is_backed(&self) -> bool {
        self.spec().join(AEL).join(MODULE).is_file()
    }
}

/// Where the project in `root` keeps the specification of `repository`.
pub(super) fn folder(root: &Path, repository: &str) -> PathBuf {
    root.join(FOLDER).join(repository)
}

/// What the paths of a reading start with, as the project's folder names
/// them: `directories/shop/` for the code, and `ael/shop/` for a
/// specification the project keeps. Each is empty or ends in `/`.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct Shown {
    code: String,
    spec: String,
}

impl Shown {
    /// What a path of code starts with.
    pub fn code(&self) -> &str {
        &self.code
    }

    /// `file`, as `ael` names it from the folder it reads, from the
    /// project's folder: one of `.ael/` or `.cox/` is the
    /// specification's, any other the code's.
    pub fn file(&self, file: &str) -> String {
        let of_spec = [AEL, COX].iter().any(|folder| {
            let below = file.strip_prefix(folder);
            below.is_some_and(|below| below.is_empty() || below.starts_with('/'))
        });
        let from = if of_spec { &self.spec } else { &self.code };
        format!("{from}{file}")
    }
}
