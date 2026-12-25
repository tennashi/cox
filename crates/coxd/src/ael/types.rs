//! The types of an AEL map, and what each of its drivers sets working:
//! what the indexes of the repository's code say below the boxes that own
//! code, put on the map `.ael/` tells (see [`super::map`]) as they are on
//! a map of a vocabulary.
//!
//! The map and the files its boxes own are written as a vocabulary (see
//! [`Vocabulary`]), whose every line is a person's and whose drivers are
//! the map's, and the map is generated of it and the indexes (see
//! [`cox_editor::map::generate`]). Of what is generated, the types are
//! kept, the level each box that owns code opens on, and each driver's
//! slice, which the lines alone give while there is no index, with its
//! levels of components placed as the map's are, of those it shows: the
//! rest of the map stays as `.ael/` tells it, its drift too.
//!
//! A box that opens on the boxes inside it and owns code itself, as
//! what those share, keeps its level: the types of that code are its
//! own, on the map and in no level, found from the types that use them.

use std::collections::BTreeMap;

use cox_editor::map::generated::{Generated, Level, Line, NodeKind, Slice, Type, Use};
use cox_editor::map::vocabulary::{Outer, Side, Vocabulary};
use cox_editor::scip::Index;
use serde_json::{Value, json};

use super::read::Bundle;

/// What follows a box's id in the id of the node that owns its code in
/// the vocabulary, where a box with a level owns none: no component's id
/// has a `:`.
const CODE: &str = ":code";

/// `map`, the map `bundle` tells of an AEL repository, with the types
/// `index` has of the code its boxes own, and what each of its drivers
/// sets working, by its lines and that code, placed as the map is:
/// `files` are the repository's, each by its path
/// from its folder, and `files_from` is that folder from the project's,
/// with a `/` after it, or empty, as the paths of `index` start.
///
/// # Errors
///
/// When the map does not read as a vocabulary: why.
pub(crate) fn typed(
    bundle: &Bundle,
    map: &Generated,
    files: &[String],
    files_from: &str,
    index: &Index,
) -> Result<Generated, String> {
    let box_of = |file: &str| {
        let id = map.files.get(&format!("{files_from}{file}"))?;
        let part = map.nodes.get(id)?.kind == NodeKind::Part;
        part.then_some(id.as_str())
    };
    let mut listed: Vec<(&str, Option<&str>)> = (files.iter())
        .map(|file| (file.as_str(), box_of(file)))
        .collect();
    listed.sort_unstable();
    listed.dedup();
    let mut claimed = BTreeMap::new();
    claims(&listed, 0, &mut claimed);
    if claimed.is_empty() && map.top.drivers.is_empty() {
        return Ok(map.clone());
    }
    let stands: BTreeMap<String, &str> = (claimed.keys())
        .filter(|owner| map.levels.contains_key(**owner))
        .map(|owner| (format!("{owner}{CODE}"), *owner))
        .collect();
    let vocabulary = Vocabulary::parse(&vocabulary(map, &claimed, &stands).to_string())
        .map_err(|error| error.problems.join("; "))?;
    let mut generated =
        cox_editor::map::generate::generate(index, &vocabulary, files_from, &[], &BTreeMap::new());
    let mut typed = map.clone();
    for (owner, level) in generated.levels {
        if level.size.is_some() && !map.levels.contains_key(&owner) {
            typed.levels.insert(owner, level);
        }
    }
    for (id, mut ty) in generated.types {
        if let Some(node) = generated.nodes.remove(&id) {
            owned_by_the_boxes(&mut ty, &stands);
            typed.nodes.insert(id.clone(), node);
            typed.types.insert(id, ty);
        }
    }
    for writer in typed.states.iter_mut().flat_map(|state| &mut state.writers) {
        let reach = generated
            .slices
            .iter()
            .filter(|slice| shows(slice, &writer.node));
        writer.drivers = reach.map(|slice| slice.driver.clone()).collect();
    }
    typed.slices = generated.slices;
    for slice in &mut typed.slices {
        bundle.place(slice);
    }
    Ok(typed)
}

/// Whether `slice` shows the node `id`: at its top, or in a level.
fn shows(slice: &Slice, id: &str) -> bool {
    let top = &slice.top;
    let mut around = top.left.iter().chain(&top.right);
    top.center == id
        || around.any(|at| at == id)
        || slice
            .levels
            .values()
            .any(|level| level.parts.contains_key(id))
}

/// Names in `ty`, for each node of `stands` it names, the box that node
/// owns the code of: as who owns it, where it and its members are used,
/// and what its fields and its functions go to.
fn owned_by_the_boxes(ty: &mut Type, stands: &BTreeMap<String, &str>) {
    let own = |node: &mut String| {
        if let Some(owner) = stands.get(node.as_str()) {
            *node = (*owner).to_owned();
        }
    };
    let used = |uses: &mut Vec<Use>| {
        uses.iter_mut()
            .filter_map(|used| used.node.as_mut())
            .for_each(own);
    };
    own(&mut ty.owner);
    used(&mut ty.uses);
    for field in &mut ty.fields {
        used(&mut field.uses);
        field.to.iter_mut().for_each(own);
    }
    for function in &mut ty.functions {
        used(&mut function.uses);
        let calls = function.calls.iter_mut();
        calls.filter_map(|call| call.node.as_mut()).for_each(own);
    }
}

/// What each owner claims of `files`, into `claimed`: `files` are in the
/// order of their paths, each with who owns it, if any does, and all in
/// one folder, whose path, with its `/`, is their first `under` bytes.
///
/// A folder all of whose files have one owner is one claim; of another,
/// the folders and the files in it are claimed each on their own. So no
/// claim is of a file another owns, or that none does, and there are few
/// of them: the map looks through them all for each symbol of the code.
pub(super) fn claims<'f>(
    files: &[(&'f str, Option<&'f str>)],
    under: usize,
    claimed: &mut BTreeMap<&'f str, Vec<&'f str>>,
) {
    let name = |file: &'f str| {
        let rest = &file[under..];
        rest.find('/')
            .map_or((rest, false), |end| (&rest[..end], true))
    };
    for inside in files.chunk_by(|(one, _), (other, _)| name(one) == name(other)) {
        let (first, owner) = inside[0];
        let (name, folder) = name(first);
        let claim = &first[..under + name.len()];
        match owner.filter(|_| inside.iter().all(|(_, other)| *other == owner)) {
            Some(owner) => claimed.entry(owner).or_default().push(claim),
            None if folder => claims(inside, claim.len() + 1, claimed),
            None => {}
        }
    }
}

/// `map` as a vocabulary, in JSON: its nodes, each with the files it
/// owns, of `claimed`, its top, with its drivers, and its levels, every
/// line a person's, so that none is made of the code between two boxes.
///
/// A vocabulary's box opens on a level or owns code, not both: each node
/// of `stands`, by id, is in no level, and owns there what the box it
/// stands for claims.
fn vocabulary(
    map: &Generated,
    claimed: &BTreeMap<&str, Vec<&str>>,
    stands: &BTreeMap<String, &str>,
) -> Value {
    let files = |owner: &str| claimed.get(owner).map_or(&[][..], Vec::as_slice);
    let standing = stands.iter().map(|(id, owner)| {
        let node = json!({ "name": id, "kind": "part", "lines": "hand", "files": files(owner) });
        (id.clone(), node)
    });
    let nodes = map.nodes.iter().map(|(id, node)| {
        let name = match node.name.trim() {
            "" => id,
            _ => &node.name,
        };
        let kind = match node.kind {
            NodeKind::Part => "part",
            _ => "outside",
        };
        let files = if map.levels.contains_key(id) {
            &[][..]
        } else {
            files(id)
        };
        let node = json!({ "name": name, "kind": kind, "lines": "hand", "files": files });
        (id.clone(), node)
    });
    let lines = |lines: &[Line]| -> Vec<Value> {
        let line = |line: &Line| json!({ "from": line.from, "to": line.to, "both": line.both, "effect": line.effect });
        lines.iter().map(line).collect()
    };
    // A level that keeps the level above around it is told with what
    // its lines reach there alone, as beside it: a type inside is wired
    // to those, and placed towards none of them.
    let reached = |level: &Level| -> BTreeMap<String, Outer> {
        let ends = level.lines.iter().flat_map(|line| [&line.from, &line.to]);
        let beside = ends.filter(|end| level.at.contains_key(*end));
        beside
            .map(|end| (end.clone(), Outer(Side::Left, 0)))
            .collect()
    };
    let levels = map.levels.iter().filter_map(|(id, level)| {
        let outer = if level.at.is_empty() {
            level.outer.clone()
        } else {
            reached(level)
        };
        let level = json!({
            "box": level.area?,
            "outer": outer,
            "parts": level.parts,
            "lines": lines(&level.lines),
        });
        Some((id.clone(), level))
    });
    let driver = |id: &&String| map.top.drivers.contains(id);
    let others: Vec<&String> = map.top.left.iter().filter(|id| !driver(id)).collect();
    json!({
        "nodes": nodes.chain(standing).collect::<serde_json::Map<String, Value>>(),
        "top": {
            "center": map.top.center,
            "drivers": map.top.drivers,
            "left": others,
            "right": map.top.right,
            "lines": lines(&map.top.lines),
        },
        "levels": levels.collect::<serde_json::Map<String, Value>>(),
    })
}

#[cfg(test)]
pub(crate) mod tests;
