//! The parts of the boxes: a container, a library that is a box, and a
//! part itself, is split into a part for each module of its source, by
//! the files alone, so that the map of a draft is laid out as its code
//! is (see [`crate::map::ael::structure`]). A part is one tree of
//! modules, or one package, and never several; and every module of a
//! box that is split is a part, so that the box owns only its root and
//! its entry points.

use std::collections::{BTreeMap, BTreeSet};

use serde::Serialize;

use super::{Named, Plan, Rules, free};
use crate::map::ael::draft::facts::known::snake;
use crate::map::ael::draft::facts::{Ecosystem, Facts, base, join, within};
use crate::map::ael::draft::meaning;

/// A part of a box: one module of its source, or one package it owns.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub(crate) struct Part {
    #[serde(flatten)]
    pub named: Named,
    /// What it owns, from the repository's root: one folder, with the
    /// file that enters it where that is beside it, or one file.
    pub owns: Vec<String>,
}

/// How much a box holds, as a scan of its files counts it.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct Size {
    /// The source files it owns, those of its parts too.
    pub files: usize,
    /// The types those files declare.
    pub types: usize,
    /// The modules right under it: the parts it has, or would have.
    pub modules: usize,
}

/// The extensions of the languages in which a file is a module.
const FILE_IS_MODULE: [&str; 8] = ["rs", "ts", "tsx", "js", "jsx", "mjs", "cjs", "py"];

/// How many types a box declares, at most, for a draft to leave it whole.
/// A draft has no index to tell by whether a box is of one
/// responsibility: this is only where it starts, and what the indexes
/// then show of the map settles it (see [`crate::map::ael::structure`]).
pub(crate) const SPLIT_ABOVE: usize = 25;

/// The files that are no module of their own, by their names without
/// the extension: what a folder or a program is entered by, and the
/// tests of the module they are in.
const NO_MODULE: [&str; 8] = [
    "main", "lib", "mod", "index", "__init__", "__main__", "tests", "test",
];

/// One module of a box, as its files lay it out.
struct Module<'f> {
    /// What its part's id ends with, before it is made an id.
    name: String,
    owns: Vec<String>,
    /// The folder its own modules are looked for in: none of a file.
    home: Option<String>,
    files: Vec<&'f str>,
}

/// The name of the file `file` without its extension, and the
/// extension.
fn stem(file: &str) -> (&str, &str) {
    let name = base(file);
    name.rsplit_once('.').unwrap_or((name, ""))
}

/// The modules of `files` right under the folder `root`: each folder
/// there, with the file beside it that enters it, and each other file
/// that is a module by itself. With `bins`, the folder `bin` holds
/// entry points and is none.
fn under<'f>(files: &[&'f str], root: &str, bins: bool) -> Vec<Module<'f>> {
    let mut folders: BTreeMap<&str, Vec<&'f str>> = BTreeMap::new();
    let mut alone: Vec<&'f str> = Vec::new();
    for file in files.iter().filter(|file| within(root, file)) {
        let below = file[root.len()..].trim_start_matches('/');
        match below.split_once('/') {
            Some((folder, _)) => folders.entry(folder).or_default().push(file),
            None => alone.push(file),
        }
    }
    if bins {
        folders.remove("bin");
    }
    let mut entered: BTreeMap<&str, Vec<&'f str>> = BTreeMap::new();
    let mut modules: Vec<Module<'f>> = Vec::new();
    for file in alone {
        let (name, extension) = stem(file);
        if folders.contains_key(name) {
            entered.entry(name).or_default().push(file);
        } else if FILE_IS_MODULE.contains(&extension) && !NO_MODULE.contains(&name) {
            modules.push(Module {
                name: name.to_owned(),
                owns: vec![(*file).to_owned()],
                home: None,
                files: vec![file],
            });
        }
    }
    for (name, mut files) in folders {
        let folder = join(root, name);
        let entered = entered.remove(name).unwrap_or_default();
        let mut owns = vec![folder.clone()];
        owns.extend(entered.iter().map(|file| (*file).to_owned()));
        files.extend(entered);
        modules.push(Module {
            name: name.to_owned(),
            owns,
            home: Some(folder),
            files,
        });
    }
    modules.sort_by(|one, other| one.owns.cmp(&other.owns));
    modules
}

/// The modules of a box that owns the source files `files`, by the
/// claims `owns`, and whose code is in the folder `home`.
///
/// Its root is `home`, or the `src` there when that holds source, and
/// each folder beside that `src` is a module too, as `plugins`. While
/// one folder under the root is all there is, the root is that folder.
/// What the box owns outside `home` is a module for each claim, whole:
/// a package it alone links, or a helper's.
fn modules<'f>(
    facts: &Facts,
    files: &[&'f str],
    owns: &[String],
    home: Option<&str>,
) -> Vec<Module<'f>> {
    let inside = |file: &str| home.is_some_and(|home| within(home, file));
    let mut found: Vec<Module<'f>> = Vec::new();
    for own in owns {
        let at = if own == "." { "" } else { own.as_str() };
        let holds = |file: &&&str| (**file == at || within(at, file)) && !inside(file);
        let held: Vec<&'f str> = files.iter().filter(holds).copied().collect();
        if held.is_empty() {
            continue;
        }
        let file = held.as_slice() == [at];
        let named = if file { stem(at).0 } else { base(at) };
        let package = facts.package(at).map(|package| package.name.clone());
        found.push(Module {
            name: package.unwrap_or_else(|| named.to_owned()),
            owns: vec![own.clone()],
            home: (!file).then(|| at.to_owned()),
            files: held,
        });
    }
    let Some(home) = home else {
        return found;
    };
    let src = join(home, "src");
    let rooted = files.iter().any(|file| within(&src, file));
    let cargo = (facts.package(home)).is_some_and(|package| package.ecosystem == Ecosystem::Cargo);
    let mut root = home.to_owned();
    if rooted {
        let beside = under(files, home, false).into_iter();
        found.extend(beside.filter(|module| module.home.as_ref().is_some_and(|at| *at != src)));
        root.clone_from(&src);
    }
    loop {
        let mut below = under(files, &root, cargo && root == src);
        match (found.is_empty(), below.as_mut_slice()) {
            (true, [alone]) if alone.home.is_some() => root = alone.home.take().unwrap_or(root),
            _ => {
                found.extend(below);
                found.sort_by(|one, other| one.owns.cmp(&other.owns));
                return found;
            }
        }
    }
}

/// The source files each container and each library that is a box of
/// `plan` owns, by its id: a file is of the claim that says the most of
/// its path, and no box's where it is left out.
fn owned<'f>(facts: &'f Facts, plan: &Plan) -> BTreeMap<String, Vec<&'f str>> {
    let containers = plan.containers.iter();
    let containers = containers.map(|container| (&container.named.id, &container.owns));
    let libraries = plan.libraries.iter();
    let libraries = libraries.map(|library| (&library.named.id, &library.owns));
    let mut claims: Vec<(&str, Option<&String>)> = Vec::new();
    for (id, owns) in containers.chain(libraries) {
        claims.extend(owns.iter().map(|own| (own.as_str(), Some(id))));
    }
    claims.extend(plan.system_owns.iter().map(|own| (own.as_str(), None)));
    let holds = |own: &str, file: &str| own == "." || own == file || within(own, file);
    let reach = |own: &str| if own == "." { 0 } else { own.len() + 1 };
    let mut files: BTreeMap<String, Vec<&'f str>> = BTreeMap::new();
    for file in &facts.sources {
        if plan.ignore.iter().any(|own| holds(own, file)) {
            continue;
        }
        let holding = claims.iter().filter(|(own, _)| holds(own, file));
        let nearest = holding.max_by_key(|(own, _)| reach(own));
        if let Some((_, Some(id))) = nearest {
            files.entry((*id).clone()).or_default().push(file);
        }
    }
    files
}

/// The parts as they are made, one box after another.
struct Split<'r, 'f> {
    rules: &'r mut Rules<'f>,
    /// Every id that is given: a part's gives way to those made before
    /// it.
    taken: BTreeSet<String>,
    parts: BTreeMap<String, Vec<Part>>,
    sizes: BTreeMap<String, Size>,
}

impl<'f> Split<'_, 'f> {
    /// Splits the box `of`, which owns `files` by the claims `owns` and
    /// whose code is in `home`, into a part for each of its modules,
    /// and each part in turn: where it has two modules or more, and
    /// either declares more than [`SPLIT_ABOVE`] types or the meaning
    /// says to split it.
    fn split(&mut self, of: &Named, files: &[&'f str], owns: &[String], home: Option<&str>) {
        let facts = self.rules.facts;
        let meaning = self.rules.meaning;
        let modules = modules(facts, files, owns, home);
        let types = |file: &&str| facts.types.get(*file).copied().unwrap_or_default();
        let size = Size {
            files: files.len(),
            types: files.iter().map(types).sum(),
            modules: modules.len(),
        };
        self.sizes.insert(of.id.clone(), size);
        let asked = meaning.split.contains(&of.id);
        if modules.len() < 2 || !(asked || size.types > SPLIT_ABOVE) {
            return;
        }
        let mut parts: Vec<Part> = Vec::new();
        for module in &modules {
            let name = Some(snake(&module.name)).filter(|name| !name.is_empty());
            let name = name.unwrap_or_else(|| "part".to_owned());
            let id = free(&mut self.taken, &format!("{}_{name}", of.id), "part");
            let said = meaning.parts.get(&id);
            let named = self.rules.named(
                &format!("parts.{id}"),
                &id,
                "part",
                &of.title,
                said.and_then(|said| said.title.as_ref()),
                said.and_then(|said| said.statement.as_ref()),
            );
            parts.push(Part {
                named,
                owns: module.owns.clone(),
            });
        }
        for (part, module) in parts.iter().zip(&modules) {
            self.split(&part.named, &module.files, &[], module.home.as_deref());
        }
        self.parts.insert(of.id.clone(), parts);
    }
}

/// Splits the containers and the libraries that are boxes of `plan`
/// into parts (see [`Split::split`]), and tells what the meaning says
/// of parts that is wrong: a name for a part there is none of, and a
/// box to split that is none, or that has no two modules.
pub(super) fn parted(rules: &mut Rules<'_>, plan: &mut Plan) {
    let facts = rules.facts;
    let meaning = rules.meaning;
    let around = plan.around.iter().map(|around| &around.named.id);
    let libraries = plan.libraries.iter().map(|library| &library.named.id);
    let containers = plan.containers.iter().map(|container| &container.named.id);
    let taken = containers.chain(libraries).chain(around);
    let mut split = Split {
        rules,
        taken: taken.chain([&plan.system.id]).cloned().collect(),
        parts: BTreeMap::new(),
        sizes: BTreeMap::new(),
    };
    let files = owned(facts, plan);
    let of = |id: &String| files.get(id).map_or(&[][..], Vec::as_slice);
    for container in plan.containers.iter().filter(|one| one.store.is_none()) {
        // The code of a container with no package is the one folder it
        // owns.
        let alone = match container.owns.as_slice() {
            [alone] if !facts.files.contains(alone) => Some(alone.as_str()),
            _ => None,
        };
        let home = container.code.as_deref().or(alone);
        let files = of(&container.named.id);
        split.split(&container.named, files, &container.owns, home);
    }
    for library in &plan.libraries {
        let home = if library.key == "." { "" } else { &library.key };
        let files = of(&library.named.id);
        split.split(&library.named, files, &library.owns, Some(home));
    }
    let Split {
        rules,
        parts,
        sizes,
        ..
    } = split;
    let ids = || parts.values().flatten().map(|part| part.named.id.as_str());
    for id in meaning
        .parts
        .keys()
        .filter(|id| !ids().any(|part| part == id.as_str()))
    {
        let told = meaning::unknown(&format!("parts.{id}"), id, "part's id", ids());
        rules.wrong("", told);
    }
    for (at, id) in meaning.split.iter().enumerate() {
        let path = format!("split[{at}]");
        let Some(size) = sizes.get(id) else {
            let what = "id of a container, of a library that is a box or of a part";
            let told = meaning::unknown(&path, id, what, sizes.keys().map(String::as_str));
            rules.wrong("", told);
            continue;
        };
        if size.modules < 2 {
            let told = format!(
                "`{path}` names `{id}`, which has {} under it: a box is split into a part for \
                 each of its modules, and one module, as one file or one flat folder, stays \
                 whole. Where `show_map` tells of several responsibilities in it, nothing in \
                 the meaning makes that go away. Tell the human, and take `{id}` out of `split`",
                match size.modules {
                    0 => "no module",
                    _ => "one module",
                }
            );
            rules.wrong(id, told);
        }
    }
    // What a part owns whole is no more its box's own.
    let whole: BTreeSet<&String> = (parts.values().flatten())
        .flat_map(|part| &part.owns)
        .collect();
    for container in &mut plan.containers {
        container.owns.retain(|own| !whole.contains(own));
    }
    for library in &mut plan.libraries {
        library.owns.retain(|own| !whole.contains(own));
    }
    plan.parts = parts;
    plan.sizes = sizes;
}

/// Which part of a plan owns what, and what each part is inside of.
pub(crate) struct Owners<'p> {
    /// What each part owns, and what the containers, the libraries and
    /// the system own themselves, which is no part's.
    claims: Vec<(&'p str, Option<&'p str>)>,
    /// The box each part is right inside of.
    parent: BTreeMap<&'p str, &'p str>,
}

impl<'p> Owners<'p> {
    pub(crate) fn of(plan: &'p Plan) -> Self {
        let containers = plan.containers.iter().flat_map(|one| &one.owns);
        let libraries = plan.libraries.iter().flat_map(|one| &one.owns);
        let others = containers.chain(libraries);
        let others = others.chain(&plan.system_owns).chain(&plan.ignore);
        let mut claims: Vec<(&str, Option<&str>)> =
            others.map(|own| (own.as_str(), None)).collect();
        let mut parent = BTreeMap::new();
        for (around, parts) in &plan.parts {
            for part in parts {
                let id = part.named.id.as_str();
                parent.insert(id, around.as_str());
                claims.extend(part.owns.iter().map(|own| (own.as_str(), Some(id))));
            }
        }
        Self { claims, parent }
    }

    /// The deepest part that owns the file or the folder `path`: none
    /// where the claim that says the most of the path is no part's.
    pub(crate) fn part(&self, path: &str) -> Option<&'p str> {
        let holds = |own: &str| own == "." || own == path || within(own, path);
        let reach = |own: &str| if own == "." { 0 } else { own.len() + 1 };
        let holding = self.claims.iter().filter(|(own, _)| holds(own));
        let nearest = holding.max_by_key(|(own, part)| (reach(own), part.is_some()));
        nearest.and_then(|(_, part)| *part)
    }

    /// The part with the id `id`, by the id the plan has.
    pub(crate) fn known(&self, id: &str) -> Option<&'p str> {
        self.parent.get_key_value(id).map(|(part, _)| *part)
    }

    /// The parts, by their ids.
    pub(crate) fn ids(&self) -> impl Iterator<Item = &'p str> + '_ {
        self.parent.keys().copied()
    }

    /// The box `id` and each box it is inside of, from itself outwards
    /// to its container or its library.
    pub(crate) fn outwards(&self, id: &'p str) -> impl Iterator<Item = &'p str> + '_ {
        std::iter::successors(Some(id), |at| self.parent.get(at).copied())
    }

    /// The two parts right inside one box that the parts `from` and
    /// `to` are, or are inside of, with that box: none where one is
    /// inside the other, or they are of two containers.
    pub(crate) fn apart(&self, from: &'p str, to: &'p str) -> Option<(&'p str, &'p str, &'p str)> {
        let from: Vec<&str> = self.outwards(from).collect();
        let to: Vec<&str> = self.outwards(to).collect();
        let shared = from.iter().rev().zip(to.iter().rev());
        let shared = shared.take_while(|(one, other)| one == other).count();
        let around = from.len().checked_sub(shared)?.checked_sub(1)?;
        let other = to.len().checked_sub(shared)?.checked_sub(1)?;
        (shared > 0).then(|| (from[around + 1], from[around], to[other]))
    }
}
