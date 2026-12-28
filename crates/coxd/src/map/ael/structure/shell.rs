//! The drift of a map, and the grain of its code, told apart from a
//! shell, with no running Cox: what the Map tab's Drift and Grain list
//! of a specification, a checkout and the indexes of its code.

use std::collections::BTreeMap;
use std::fmt::Write as _;
use std::io::Read as _;
use std::path::Path;

use cox_editor::map::generated::{Drift, Finding, Grain};
use cox_editor::scip::Index;
use prost::Message as _;

use crate::map::ael::{Shown, Workspace, map, types};

const USAGE: &str = "usage: map_drift beside <checkout> <index>... | \
                     apart <project> <repository> <checkout> <index>...";

/// The drift of the map of a checkout, then the grain of its code, each
/// under its head with how many there are of each kind, as `arguments`
/// say: `beside
/// <checkout> <index>...` where the checkout keeps its own `.ael/`, or
/// `apart <project> <repository> <checkout> <index>...` where the
/// project keeps it, in `ael/<repository>`. Each index is a SCIP index
/// of the checkout's code, gzipped if its name ends in `.gz`, as Cox
/// caches them.
///
/// # Errors
///
/// How it is used, when the arguments say neither, or why the
/// specification or an index does not read.
pub fn in_shell(arguments: &[String]) -> Result<String, String> {
    let whole = |folder: &String| {
        std::path::absolute(folder).map_err(|error| format!("{folder} is no path: {error}"))
    };
    let (workspace, indexes) = match arguments {
        [how, checkout, indexes @ ..] if how == "beside" => {
            (Workspace::beside(&whole(checkout)?), indexes)
        }
        [how, project, repository, checkout, indexes @ ..] if how == "apart" => {
            let workspace = Workspace::apart(&whole(project)?, repository, &whole(checkout)?);
            (workspace, indexes)
        }
        _ => return Err(USAGE.to_owned()),
    };
    let read = workspace.read();
    let bundle = read.bundle.as_ref().map_err(|why| why.join("\n"))?;
    let files = map::files_of(workspace.code());
    let declared = map::generated(bundle, &files, &Shown::default());
    let mut documents = Vec::new();
    for index in indexes {
        documents.extend(index_at(Path::new(index))?.documents);
    }
    let typed = types::typed(bundle, &declared, &files, "", &Index { documents })?;
    Ok(told(&typed.drift, &typed.grain))
}

/// `drift`, then `grain`, each under its head.
pub(super) fn told(drift: &[Drift], grain: &[Grain]) -> String {
    format!(
        "{}\n\n{}",
        section("Drift", drift),
        section("Code grain", grain)
    )
}

/// `found` under `head`, with how many there are: how many of each
/// kind, as their ids start, then each with its text and its places.
fn section<K>(head: &str, found: &[Finding<K>]) -> String {
    let mut kinds: BTreeMap<&str, usize> = BTreeMap::new();
    let mut told = String::new();
    for found in found {
        let kind = found.id.split(':').next().unwrap_or_default();
        *kinds.entry(kind).or_default() += 1;
        let _ = write!(told, "\n\n{}\n  {}", found.id, found.text);
        for site in &found.at {
            let _ = write!(told, "\n  {}:{}", site.file, site.line);
            if !site.within.is_empty() {
                let _ = write!(told, " {}", site.within);
            }
        }
    }
    let mut text = format!("{head}: {}", found.len());
    for (kind, count) in kinds {
        let _ = write!(text, "\n{kind}: {count}");
    }
    text + &told
}

/// The index kept in `file`.
fn index_at(file: &Path) -> Result<Index, String> {
    let unread = |error: std::io::Error| format!("{} was not read: {error}", file.display());
    let mut bytes = std::fs::read(file).map_err(unread)?;
    if file.extension().is_some_and(|extension| extension == "gz") {
        let mut plain = Vec::new();
        let mut gz = flate2::read::GzDecoder::new(bytes.as_slice());
        gz.read_to_end(&mut plain).map_err(unread)?;
        bytes = plain;
    }
    Index::decode(bytes.as_slice())
        .map_err(|error| format!("{} is no index: {error}", file.display()))
}
