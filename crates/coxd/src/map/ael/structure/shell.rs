//! The drift of a map told from a shell, with no running Cox: what the
//! Map tab's Drift lists of a specification, a checkout and the indexes
//! of its code.

use std::collections::BTreeMap;
use std::fmt::Write as _;
use std::io::Read as _;
use std::path::Path;

use cox_editor::scip::Index;
use prost::Message as _;

use crate::map::ael::{Shown, Workspace, map, types};

const USAGE: &str = "usage: map_drift beside <checkout> <index>... | \
                     apart <project> <repository> <checkout> <index>...";

/// The drift of the map of a checkout, as `arguments` say: `beside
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
    let mut kinds: BTreeMap<String, usize> = BTreeMap::new();
    let mut told = String::new();
    for drift in &typed.drift {
        let kind = serde_json::to_value(drift.kind).map_err(|error| error.to_string())?;
        *kinds
            .entry(kind.as_str().unwrap_or_default().to_owned())
            .or_default() += 1;
        let _ = write!(told, "\n\n{}\n  {}", drift.id, drift.text);
        for site in &drift.at {
            let _ = write!(told, "\n  {}:{} {}", site.file, site.line, site.within);
        }
    }
    let kinds: Vec<String> = kinds
        .iter()
        .map(|(kind, count)| format!("{kind}: {count}"))
        .collect();
    Ok(format!("{}{told}", kinds.join("\n")))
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
