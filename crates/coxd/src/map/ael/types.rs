//! The types of an AEL map and its functions of no type, and what each
//! of its drivers sets working:
//! what the indexes of the repository's code say below the boxes that own
//! code, put on the map `.ael/` tells (see [`super::map`]).
//!
//! The map's boxes, as it places them, each with the files it owns, are
//! what the code is read against (see [`Boxes`] and
//! [`cox_map::generate`]): that gives those, the level each
//! box that owns code opens on, and each driver's slice, which the lines
//! alone give while there is no index, with its levels of components
//! placed as the map's are, of those it shows. The rest of the map stays
//! as `.ael/` tells it, its drift too, which what the indexes show of
//! how the code is laid out follows, beside the code's grain (see
//! [`super::structure`]).
//!
//! A library, which sits in the level of each box that holds it, and a
//! box inside one open on a level under each holder: of boxes as the
//! map has them, and of types and functions as the code gives them, the
//! same under each (see [`Generated::shared`]).
//!
//! A box that opens on the boxes inside it and owns code itself, as
//! what those share, keeps its level: the types and the functions of
//! that code are its own, on the map and in no level, found from what
//! uses them.

use std::collections::BTreeMap;

use cox_map::boxes::{self, Boxes, Outer, Side};
use cox_map::generated::{Field, Function, Generated, Level, Line, NodeKind, Slice, Type, Use};
use cox_map::scip::Index;

use super::read::Bundle;

/// What follows a box's id in the id of the node that owns its code
/// among the [`Boxes`], where a box with a level owns none: no
/// component's id has a `:`.
const CODE: &str = ":code";

/// `map`, the map `bundle` tells of an AEL repository, with the types and
/// the functions of no type `index` has of the code its boxes own, and what each of its drivers
/// sets working, by its lines and that code, placed as the map is:
/// `files` are the repository's, each by its path
/// from its folder, and `files_from` is that folder from the project's,
/// with a `/` after it, or empty, as the paths of `index` start.
///
/// # Errors
///
/// When the code cannot be read against the map's boxes, as where a
/// component is inside itself: why (see [`Boxes::check`]).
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
        .filter(|owner| opens_on_boxes(map, owner))
        .map(|owner| (format!("{owner}{CODE}"), *owner))
        .collect();
    let boxes = boxes(map, &claimed, &stands);
    boxes.check().map_err(|problems| problems.join("; "))?;
    let found = cox_map::generate::generate(index, &boxes, files_from);
    let structure = found.structure;
    let mut typed = map.clone();
    for (owner, level) in found.levels {
        typed.levels.entry(owner).or_insert(level);
    }
    for (owner, under) in found.shared {
        let shared = typed.shared.entry(owner).or_default();
        for (holder, level) in under {
            shared.entry(holder).or_insert(level);
        }
    }
    typed.nodes.extend(found.nodes);
    for (id, mut ty) in found.types {
        owned_by_the_boxes(&mut ty, &stands);
        typed.types.insert(id, ty);
    }
    for (id, mut free) in found.functions {
        let own = |node: &mut String| named_by_its_box(node, &stands);
        own(&mut free.owner);
        function_owned_by_the_boxes(&mut free.function, &own);
        members_owned_by_the_boxes(&mut free.fields, &mut free.functions, &own);
        typed.functions.insert(id, free);
    }
    for writer in typed.states.iter_mut().flat_map(|state| &mut state.writers) {
        let reach = found.slices.iter();
        let reach = reach.filter(|slice| shows(slice, &writer.node));
        writer.drivers = reach.map(|slice| slice.driver.clone()).collect();
    }
    typed.slices = found.slices;
    for slice in &mut typed.slices {
        bundle.place(slice);
    }
    let (drift, grain) = super::structure::found(bundle, &typed, &structure);
    typed.drift.extend(drift);
    typed.grain = grain;
    Ok(typed)
}

/// Whether the box `id` of `map` opens on a level of boxes: its own, or,
/// of a library and a box inside one, one under each holder.
fn opens_on_boxes(map: &Generated, id: &str) -> bool {
    map.levels.contains_key(id) || map.shared.contains_key(id)
}

/// Whether `slice` shows the node `id`: at its top, or in a level.
fn shows(slice: &Slice, id: &str) -> bool {
    let top = &slice.top;
    let mut around = top.left.iter().chain(&top.right);
    let shared = slice.shared.values().flat_map(BTreeMap::values);
    top.center == id
        || around.any(|at| at == id)
        || (slice.levels.values().chain(shared)).any(|level| level.parts.contains_key(id))
}

/// Names in `ty`, for each node of `stands` it names, the box that node
/// owns the code of: as who owns it, where it and its members are used,
/// and what its fields and its functions go to.
fn owned_by_the_boxes(ty: &mut Type, stands: &BTreeMap<String, &str>) {
    let own = |node: &mut String| named_by_its_box(node, stands);
    own(&mut ty.owner);
    used_by_the_boxes(&mut ty.uses, &own);
    members_owned_by_the_boxes(&mut ty.fields, &mut ty.functions, &own);
}

/// The same of the members of a card, a type's or those of a function of
/// none, where `own` names a node so.
fn members_owned_by_the_boxes(
    fields: &mut [Field],
    functions: &mut [Function],
    own: &impl Fn(&mut String),
) {
    for field in fields {
        used_by_the_boxes(&mut field.uses, own);
        field.to.iter_mut().for_each(own);
    }
    for function in functions {
        function_owned_by_the_boxes(function, own);
    }
}

/// The same of a function, a member or one that has a card.
fn function_owned_by_the_boxes(function: &mut Function, own: &impl Fn(&mut String)) {
    used_by_the_boxes(&mut function.uses, own);
    let calls = function.calls.iter_mut();
    calls.filter_map(|call| call.node.as_mut()).for_each(own);
}

fn used_by_the_boxes(uses: &mut [Use], own: &impl Fn(&mut String)) {
    let nodes = uses.iter_mut().filter_map(|used| used.node.as_mut());
    nodes.for_each(own);
}

/// Has `node`, where it is one of `stands`, be the box it stands for.
fn named_by_its_box(node: &mut String, stands: &BTreeMap<String, &str>) {
    if let Some(owner) = stands.get(node.as_str()) {
        *node = (*owner).to_owned();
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

/// The boxes of `map`, as it places them: its nodes, each with the files
/// it owns, of `claimed`, its top, with its drivers, and its levels of
/// components, each with its lines: those of a library and of a box
/// inside one under each holder, as the map has them. Not the lines a
/// box keeps as it opens, to its own edge, which the level above has:
/// the boxes are told as placed, and the code is read against the lines
/// that go on to a part.
///
/// A box opens on a level or owns code, not both: each node of `stands`,
/// by id, is in no level, and owns there what the box it stands for
/// claims.
fn boxes(
    map: &Generated,
    claimed: &BTreeMap<&str, Vec<&str>>,
    stands: &BTreeMap<String, &str>,
) -> Boxes {
    let files = |owner: &str| -> Vec<String> {
        let claimed = claimed.get(owner).into_iter().flatten();
        claimed.map(|file| (*file).to_owned()).collect()
    };
    let standing = stands.iter().map(|(id, owner)| {
        let node = boxes::Node {
            outside: false,
            files: files(owner),
        };
        (id.clone(), node)
    });
    let nodes = map.nodes.iter().map(|(id, node)| {
        let owns = !opens_on_boxes(map, id);
        let node = boxes::Node {
            outside: node.kind != NodeKind::Part,
            files: if owns { files(id) } else { Vec::new() },
        };
        (id.clone(), node)
    });
    let lines = |lines: &[Line]| -> Vec<boxes::Line> {
        let line = |line: &Line| boxes::Line {
            from: line.from.clone(),
            to: line.to.clone(),
            both: line.both,
            mutual: line.mutual,
            effect: line.effect,
        };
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
    let placed = |id: &str, level: &Level| -> Option<boxes::Level> {
        let mut level = level.clone();
        level.lines.retain(|line| line.from != id && line.to != id);
        let outer = if level.at.is_empty() {
            level.outer.clone()
        } else {
            reached(&level)
        };
        Some(boxes::Level {
            area: level.area?,
            outer,
            parts: level.parts.clone(),
            lines: lines(&level.lines),
        })
    };
    let levels = map.levels.iter();
    let levels = levels.filter_map(|(id, level)| Some((id.clone(), placed(id, level)?)));
    let shared = map.shared.iter().map(|(id, under)| {
        let under = under.iter();
        let under = under.filter_map(|(holder, level)| Some((holder.clone(), placed(id, level)?)));
        (id.clone(), under.collect())
    });
    let driver = |id: &&String| map.top.drivers.contains(id);
    let others = map.top.left.iter().filter(|id| !driver(id));
    Boxes {
        nodes: nodes.chain(standing).collect(),
        top: boxes::Top {
            center: map.top.center.clone(),
            drivers: map.top.drivers.clone(),
            left: others.cloned().collect(),
            right: map.top.right.clone(),
            lines: lines(&map.top.lines),
        },
        levels: levels.collect(),
        shared: shared.collect(),
    }
}

#[cfg(test)]
pub(crate) mod tests;
