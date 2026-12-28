//! What the indexes of the code show of the map `.ael/` tells, in two
//! classes that are told apart: nothing here fails a check.
//!
//! A container is the package of an entry point, and a component the
//! tree of one module inside it, or a library the container links. Each
//! level of the map is held to that, the levels of a library too, by
//! what the index says of the code (see [`Structure`]).
//!
//! Drift is where `.ael/` and the code disagree, so that one of them is
//! to change ([`DRIFT`]):
//!
//! - a box with components inside it owns only its root and its entry
//!   points: a module it owns beside them is in no box of its level
//!   ([`DriftKind::UnmappedSubmodule`]);
//! - a component with none inside it owns one tree of modules, or one
//!   package ([`DriftKind::MixedModules`]);
//! - a component with none inside it, and more types than are read at a
//!   glance, has them in one module: where the code splits them over
//!   several, `.ael/` does not follow it with components inside
//!   ([`DriftKind::UnsplitSubmodules`]);
//! - a component whose code names the code of another has a line to it
//!   ([`DriftKind::UndeclaredDependency`]).
//!
//! The code's grain is where `.ael/` shows the code as it is, and the
//! code itself is flat or large: there is nothing for `.ael/` to follow
//! until the code changes ([`GRAIN`]):
//!
//! - a level shows more components than are read at a glance
//!   ([`GrainKind::CrowdedLevel`]);
//! - a component with none inside it has more types than are read at a
//!   glance, all in one module ([`GrainKind::LargeModule`]).
//!
//! The system is held to none of the first two: what it owns itself is
//! what all inside it share. And no line is asked between a box and one
//! it is inside of, as each uses what the boxes around it share.
//!
//! A line is what `.ael/` says, not what the map draws of it: a `uses`
//! from the one that says it, a boundary both ways, and an interface
//! from each that consumes it to each that implements it (see
//! [`declared`]).
//!
//! Tests are no part of it: a file of tests is of no module, and what
//! it names is no dependency.

use std::collections::{BTreeMap, BTreeSet};

use cox_map::generate::{File, Structure};
use cox_map::generated::found::{Counted, Drift, DriftKind, Finding, Grain, GrainKind, Site};
use cox_map::generated::{Generated, NodeKind, Type};

use super::held::Held;
use super::read::Bundle;

/// How many components a level shows, at most, before it is crowded.
pub(crate) const PARTS_MOST: usize = 15;

/// How many types a component with no components inside it shows, at
/// most, before it is large.
pub(crate) const TYPES_MOST: usize = 25;

/// How many places something found is told with, at most.
const SITES_MOST: usize = 5;

/// How many of the modules of a component's types a text names, at most.
const NAMED_MOST: usize = 12;

/// How many modules a text names, at most.
const MODULES_MOST: usize = 40;

/// The indexer of Cargo's packages, whose targets are modules right
/// under their package: `bin`, `test`, `example` and `bench` above the
/// target's name, and the others alone.
const CARGO: &str = "rust-analyzer";
const TARGETS_NAMED: &[&str] = &["bin", "test", "example", "bench"];
const TARGETS_ALONE: &[&str] = &["custom-build", "proc-macro", "lib"];

/// The files a folder is entered by, where each file is a module.
const ENTERED_BY: &[&str] = &["main", "index", "mod", "__init__", "__main__"];

/// The rules of drift, each with what it finds.
const DRIFT: &[fn(&Laid<'_>) -> Vec<Drift>] = &[unmapped, mixed, unsplit, undeclared];

/// The rules of the code's grain, each with what it finds.
const GRAIN: &[fn(&Laid<'_>) -> Vec<Grain>] = &[crowded, large];

/// What is found of the map `map` of `bundle`, with its types, against
/// how `structure` says the code is laid out, its drift and the code's
/// grain: each in the order of its rules, then of the boxes.
pub(super) fn found(
    bundle: &Bundle,
    map: &Generated,
    structure: &Structure,
) -> (Vec<Drift>, Vec<Grain>) {
    let part = |id: &&str| {
        let ours = bundle.components.get(*id).is_some_and(|of| !of.external);
        ours && map
            .nodes
            .get(*id)
            .is_some_and(|node| node.kind == NodeKind::Part)
    };
    let owner = |file: &File| {
        let code = !file.test && !file.module.is_empty();
        let (id, _) = bundle
            .components
            .get_key_value(map.files.get(&file.path)?)?;
        Some(id.as_str()).filter(|id| code && part(id))
    };
    let laid = Laid {
        bundle,
        held: bundle.held(&bundle.lines()),
        declared: declared(bundle),
        map,
        structure,
        owner: structure.files.iter().map(owner).collect(),
    };
    let drift = DRIFT.iter().flat_map(|rule| rule(&laid));
    let grain = GRAIN.iter().flat_map(|rule| rule(&laid));
    (drift.collect(), grain.collect())
}

/// The map and the code it is held to.
struct Laid<'a> {
    bundle: &'a Bundle,
    held: Held<'a>,
    declared: Vec<(&'a str, &'a str)>,
    map: &'a Generated,
    structure: &'a Structure,
    /// The component that owns each file of the code, by the file's
    /// place: none of tests, of a file that defines nothing, and of one
    /// no component of the system owns.
    owner: Vec<Option<&'a str>>,
}

/// The files of one language's package.
type Package<'a> = (&'a str, &'a str);

impl<'a> Laid<'a> {
    /// The components of the system that are inside another: those a
    /// rule of modules holds.
    fn inner(&self) -> impl Iterator<Item = &'a str> + '_ {
        let bundle = self.bundle;
        let inner = |(id, component): (&'a String, &'a super::read::Component)| {
            let held = !component.external && component.parent.is_some();
            held.then_some(id.as_str())
        };
        bundle.components.iter().filter_map(inner)
    }

    fn file(&self, at: usize) -> &'a File {
        &self.structure.files[at]
    }

    /// The files `id` owns itself, by package.
    fn own(&self, id: &str) -> BTreeMap<Package<'a>, Vec<usize>> {
        self.by_package(|owner| owner == id)
    }

    /// The files the components inside `id` own, all the way down, by
    /// package.
    fn below(&self, id: &str) -> BTreeMap<Package<'a>, Vec<usize>> {
        let bundle = self.bundle;
        self.by_package(|owner| owner != id && bundle.outwards(owner).any(|at| at == id))
    }

    fn by_package(&self, of: impl Fn(&'a str) -> bool) -> BTreeMap<Package<'a>, Vec<usize>> {
        let mut files: BTreeMap<Package<'a>, Vec<usize>> = BTreeMap::new();
        for (at, owner) in self.owner.iter().enumerate() {
            if owner.is_some_and(&of) {
                let file = self.file(at);
                let package = (file.indexer.as_str(), file.package.as_str());
                files.entry(package).or_default().push(at);
            }
        }
        files
    }

    /// The parts all the modules of `files` start with.
    fn shared(&self, files: &[usize]) -> &'a [String] {
        let mut modules = files.iter().map(|at| self.file(*at).module.as_slice());
        let first = modules.next().unwrap_or_default();
        modules.fold(first, |shared, module| &shared[..same(shared, module)])
    }

    /// Whether a line is said from `from` to `to`, or between boxes
    /// around or inside them, as a line is drawn on every level.
    fn said(&self, from: &str, to: &str) -> bool {
        let bundle = self.bundle;
        let said = |(one, other): &(&str, &str)| bundle.meets(one, from) && bundle.meets(other, to);
        self.declared.iter().any(said)
    }

    /// The files `id` owns itself, each with the module it is of beside
    /// the box's root and its entry points, if it is of one (see
    /// [`under`]).
    ///
    /// Where the components inside the box own code of a package, the
    /// box's root there is the module all of that code is in, or one
    /// above it, and a module of the box that is neither is told by its
    /// first part that is not theirs. Of a package none of them owns
    /// code of, the box's root is the module all it owns there is in,
    /// and what it owns beside that root and its entry points is one
    /// such module, whole: a library the box links, which is a
    /// component of it.
    fn beside(&self, id: &str) -> Vec<(usize, Option<String>)> {
        let below = self.below(id);
        let mut files = Vec::new();
        for (package, own) in self.own(id) {
            let theirs = below.get(&package);
            let root = self.shared(theirs.unwrap_or(&own));
            for at in &own {
                let file = self.file(*at);
                let module =
                    under(file, same(&file.module, root)).map(|module| match (theirs, root) {
                        (Some(_), _) => module,
                        (None, []) => package.1.to_owned(),
                        (None, root) => root.join("/"),
                    });
                files.push((*at, module));
            }
        }
        files
    }

    /// The box `id` as a text names it: by its title, then its id, or
    /// by its id alone where that is its title.
    fn titled(&self, id: &str) -> String {
        match self.map.nodes.get(id) {
            Some(node) if node.name != id => format!("{} (`{id}`)", node.name),
            _ => format!("`{id}`"),
        }
    }

    /// The components with none inside them that have more types than
    /// [`TYPES_MOST`], each with its types by module, the module with
    /// most first.
    fn full(&self) -> Vec<Full<'a>> {
        let mut owned: BTreeMap<&str, BTreeMap<&str, Vec<&Type>>> = BTreeMap::new();
        for ty in self.map.types.values() {
            let modules = owned.entry(ty.owner.as_str()).or_default();
            modules.entry(ty.module.as_str()).or_default().push(ty);
        }
        let mut full = Vec::new();
        for (id, modules) in owned {
            let types: usize = modules.values().map(Vec::len).sum();
            let known = self.bundle.components.get_key_value(id);
            let leaf = known.is_some_and(|(id, _)| self.bundle.parts(&self.held, id).is_empty());
            if !leaf || types <= TYPES_MOST {
                continue;
            }
            let mut modules: Vec<(&str, Vec<&Type>)> = modules.into_iter().collect();
            modules.sort_by(|one, other| other.1.len().cmp(&one.1.len()).then(one.0.cmp(other.0)));
            full.push(Full { id, types, modules });
        }
        full
    }

    /// The top of the file at `at`.
    /// The top of the file at `at`.
    fn top(&self, at: usize) -> Site {
        Site {
            file: self.file(at).path.clone(),
            line: 1,
            within: String::new(),
        }
    }
}

/// A component with none inside it and more types than are read at a
/// glance.
struct Full<'a> {
    id: &'a str,
    types: usize,
    /// Its types by module, the module with most first.
    modules: Vec<(&'a str, Vec<&'a Type>)>,
}

/// What is found of `of`, of the kind `kind`, which ids name `named`.
fn finding<K>(
    named: &str,
    kind: K,
    of: &str,
    nodes: &[&str],
    text: String,
    at: Vec<Site>,
) -> Finding<K> {
    Finding {
        id: format!("{named}:{of}"),
        kind,
        nodes: nodes.iter().map(|node| (*node).to_owned()).collect(),
        text,
        at,
    }
}

/// Where the first of `types` is defined, by file, then line.
fn first(types: &[&Type]) -> Option<Site> {
    let first = types.iter().min_by_key(|ty| (ty.file.as_str(), ty.line))?;
    Some(Site {
        file: first.file.clone(),
        line: first.line,
        within: String::new(),
    })
}

/// `names`, each with its count.
fn counted<'n>(names: impl Iterator<Item = (&'n str, usize)>) -> Vec<Counted> {
    let counted = names.map(|(name, count)| Counted {
        name: name.to_owned(),
        count,
    });
    counted.collect()
}

/// The lines `.ael/` says, each from the component whose code may name
/// the other's to that other: a `uses` from the one that says it,
/// whatever it goes by; a boundary both ways, as it tells which way what
/// it carries goes, and the code of either end may name the other's; and
/// an interface from each that consumes it to each that implements it.
///
/// None between a component and one it is inside of: it would say a
/// line between all inside the one and the other, which no rule asks.
pub(crate) fn declared(bundle: &Bundle) -> Vec<(&str, &str)> {
    let mut lines: BTreeSet<(&str, &str)> = BTreeSet::new();
    for boundary in bundle.boundaries.values() {
        let (from, to) = (boundary.from_comp.id.as_str(), boundary.to_comp.id.as_str());
        lines.extend([(from, to), (to, from)]);
    }
    for (id, component) in &bundle.components {
        let uses = component.uses.iter();
        lines.extend(uses.map(|(target, _)| (id.as_str(), target.as_str())));
        for interface in &component.consumes {
            let implements = bundle.components.iter();
            let implements = implements.filter(|(_, other)| other.implements.contains(interface));
            lines.extend(implements.map(|(to, _)| (id.as_str(), to.as_str())));
        }
    }
    let known = |id: &str| bundle.components.contains_key(id);
    lines.retain(|(from, to)| known(from) && known(to) && !bundle.meets(from, to));
    lines.into_iter().collect()
}

/// The module of `file` right under the first `root` parts of it, by
/// name: none of a file that is that root itself, or an entry point of
/// it, which is no module of its own. A target of Cargo's is one under
/// its package, and the modules of a target are told under it; where
/// each file is a module, the file a folder is entered by is one.
fn under(file: &File, root: usize) -> Option<String> {
    let rest = file.module.get(root..)?;
    let cargo = file.indexer == CARGO && root == 1;
    let named = |kind: &String| cargo && TARGETS_NAMED.contains(&kind.as_str());
    let enters = |name: &String| file.indexer != CARGO && ENTERED_BY.contains(&name.as_str());
    let ends = match rest {
        [] => return None,
        [kind] if cargo && TARGETS_ALONE.contains(&kind.as_str()) => return None,
        [kind, _] if named(kind) => return None,
        [kind, _, _, ..] if named(kind) => root + 3,
        [name] if enters(name) => return None,
        [name, extension] if enters(name) && file.path.ends_with(&format!(".{extension}")) => {
            return None;
        }
        _ => root + 1,
    };
    Some(file.module[..ends].join("/"))
}

/// How many parts `one` and `other` start with alike.
fn same(one: &[String], other: &[String]) -> usize {
    let alike = one
        .iter()
        .zip(other)
        .take_while(|(one, other)| one == other);
    alike.count()
}

/// `names`, each in backticks with what is said of it: the first `most`
/// of them, and how many more there are.
fn named<'n>(names: impl ExactSizeIterator<Item = (&'n str, String)>, most: usize) -> String {
    let more = names.len().saturating_sub(most);
    let mut told: Vec<String> = names
        .take(most)
        .map(|(name, said)| format!("`{name}`{said}"))
        .collect();
    if more > 0 {
        told.push(format!("and {more} more"));
    }
    told.join(", ")
}

fn files_counted(count: usize) -> String {
    match count {
        1 => String::new(),
        count => format!(" ({count} files)"),
    }
}

/// Each box with components inside it that owns modules itself beside
/// its root and its entry points (see [`Laid::beside`]).
fn unmapped(laid: &Laid<'_>) -> Vec<Drift> {
    let mut found = Vec::new();
    for id in laid.inner() {
        if laid.bundle.inside(id).next().is_none() {
            continue;
        }
        let mut modules: BTreeMap<String, Vec<usize>> = BTreeMap::new();
        for (at, module) in laid.beside(id) {
            if let Some(module) = module {
                modules.entry(module).or_default().push(at);
            }
        }
        if modules.is_empty() {
            continue;
        }
        let names = modules.iter();
        let names = names.map(|(module, files)| (module.as_str(), files_counted(files.len())));
        let (them, each) = match modules.len() {
            1 => ("it", "it"),
            _ => ("them", "each"),
        };
        let text = format!(
            "{} owns {} itself that no component inside it owns, so its level shows {them} in \
             no box: {}. Declare a component inside `{id}` for {each}, or have one that is \
             there own it",
            laid.titled(id),
            count(modules.len(), "module"),
            named(names, MODULES_MOST),
        );
        let sites = modules.values().map(|files| laid.top(files[0]));
        let sites = sites.take(SITES_MOST).collect();
        let kind = DriftKind::UnmappedSubmodule {
            modules: counted(
                modules
                    .iter()
                    .map(|(name, files)| (name.as_str(), files.len())),
            ),
        };
        found.push(finding("unmapped-submodule", kind, id, &[id], text, sites));
    }
    found
}

/// Each component with none inside it that owns several trees of
/// modules, or several packages, of one language.
///
/// What it owns of a package is one tree when no other component owns
/// code in the module all of it is in, as the files of a folder that is
/// the component's alone, or when it owns what that module is entered
/// by, as `chat.rs` above `chat/turn`, unless that module is the whole
/// package. Else it is a tree for each module right under that one, but
/// the entry points (see [`under`]).
fn mixed(laid: &Laid<'_>) -> Vec<Drift> {
    let mut found = Vec::new();
    for id in laid.inner() {
        if laid.bundle.inside(id).next().is_some() {
            continue;
        }
        let mut languages: BTreeMap<&str, BTreeMap<String, Vec<usize>>> = BTreeMap::new();
        for (package, files) in laid.own(id) {
            let shared = laid.shared(&files);
            let root = shared.len();
            let entered = root > 1 && files.iter().any(|at| under(laid.file(*at), root).is_none());
            let alone = || {
                let theirs = |(at, owner): (usize, Option<&str>)| {
                    let file = laid.file(at);
                    let here = (file.indexer.as_str(), file.package.as_str()) == package;
                    here && owner.is_some_and(|owner| owner != id)
                        && file.module.starts_with(shared)
                };
                !laid.owner.iter().copied().enumerate().any(theirs)
            };
            let trees = languages.entry(package.0).or_default();
            if entered || alone() {
                let name = match shared {
                    [] => package.1.to_owned(),
                    shared => shared.join("/"),
                };
                trees.entry(name).or_default().extend(files);
                continue;
            }
            for at in files {
                if let Some(tree) = under(laid.file(at), root) {
                    trees.entry(tree).or_default().push(at);
                }
            }
        }
        let apart = languages.values().filter(|trees| trees.len() > 1);
        let trees: Vec<(&String, &Vec<usize>)> = apart.flatten().collect();
        if trees.is_empty() {
            continue;
        }
        let names = trees.iter();
        let names = names.map(|(tree, files)| (tree.as_str(), files_counted(files.len())));
        let text = format!(
            "{} owns {} module trees that are apart: {}. Declare a component for each, or \
             gather them under one module in the code",
            laid.titled(id),
            trees.len(),
            named(names, MODULES_MOST),
        );
        let sites = trees.iter().map(|(_, files)| laid.top(files[0]));
        let sites = sites.take(SITES_MOST).collect();
        let kind = DriftKind::MixedModules {
            trees: counted(
                trees
                    .iter()
                    .map(|(name, files)| (name.as_str(), files.len())),
            ),
        };
        found.push(finding("mixed-modules", kind, id, &[id], text, sites));
    }
    found
}

/// Each component with none inside it whose types, more than
/// [`TYPES_MOST`], are in several modules: the code is split, and
/// `.ael/` does not follow it. With where each module's first type is.
fn unsplit(laid: &Laid<'_>) -> Vec<Drift> {
    let mut found = Vec::new();
    for Full { id, types, modules } in laid.full() {
        if modules.len() < 2 {
            continue;
        }
        let names = modules.iter();
        let names = names.map(|(module, types)| (*module, format!(" ({})", types.len())));
        let text = format!(
            "{} has {types} types over {} modules, more than the {TYPES_MOST} a box shows at \
             a glance, and no components inside it: {}. Declare a component inside `{id}` \
             for each module",
            laid.titled(id),
            modules.len(),
            named(names, NAMED_MOST),
        );
        let sites = modules.iter().filter_map(|(_, types)| first(types));
        let sites = sites.take(SITES_MOST).collect();
        let kind = DriftKind::UnsplitSubmodules {
            types,
            most: TYPES_MOST,
            modules: counted(modules.iter().map(|(name, types)| (*name, types.len()))),
        };
        found.push(finding("unsplit-submodules", kind, id, &[id], text, sites));
    }
    found
}

/// Each level that shows more components than [`PARTS_MOST`]: those
/// inside the box it opens, with the libraries the box holds. With the
/// box's own root and entry points, which the modules that are flat are
/// right under.
fn crowded(laid: &Laid<'_>) -> Vec<Grain> {
    let mut found = Vec::new();
    for id in laid.bundle.components.keys() {
        let parts = laid.bundle.parts(&laid.held, id).len();
        if parts <= PARTS_MOST {
            continue;
        }
        let text = format!(
            "{} shows {parts} components on one level, more than the {PARTS_MOST} read at a \
             glance. `.ael/` shows the code as it is: the modules right under it are flat. \
             Gather some under a module of their own in the code, then declare that module \
             as a component around theirs",
            laid.titled(id),
        );
        let entered = laid.beside(id).into_iter();
        let entered = entered.filter(|(_, module)| module.is_none());
        let sites = entered.map(|(at, _)| laid.top(at)).take(SITES_MOST);
        let kind = GrainKind::CrowdedLevel {
            parts,
            most: PARTS_MOST,
        };
        found.push(finding(
            "crowded-level",
            kind,
            id,
            &[id],
            text,
            sites.collect(),
        ));
    }
    found
}

/// Each component with none inside it whose types, more than
/// [`TYPES_MOST`], are all in one module. With the files that hold
/// them, the one with most first, each at its first type.
fn large(laid: &Laid<'_>) -> Vec<Grain> {
    let mut found = Vec::new();
    for Full { id, types, modules } in laid.full() {
        let [(module, of)] = modules.as_slice() else {
            continue;
        };
        let text = format!(
            "{} has {types} types in one module, `{module}`, more than the {TYPES_MOST} a \
             box shows at a glance. `.ael/` shows the code as it is: the module is large. \
             Split it into submodules in the code, then declare a component for each",
            laid.titled(id),
        );
        let mut files: BTreeMap<&str, Vec<&Type>> = BTreeMap::new();
        for ty in of {
            files.entry(ty.file.as_str()).or_default().push(ty);
        }
        let mut files: Vec<Vec<&Type>> = files.into_values().collect();
        files.sort_by_key(|types| std::cmp::Reverse(types.len()));
        let sites = files.iter().filter_map(|types| first(types));
        let sites = sites.take(SITES_MOST).collect();
        let kind = GrainKind::LargeModule {
            types,
            most: TYPES_MOST,
            module: (*module).to_owned(),
        };
        found.push(finding("large-module", kind, id, &[id], text, sites));
    }
    found
}

/// Each two components of which the code of the one names the code of
/// the other, outside tests, with no line said from the one to the
/// other: with the first places that name it.
///
/// None between a box and one it is inside of: what a box owns itself is
/// what all inside it share, as the system's is the whole system's, and
/// its entry points start what is inside it.
fn undeclared(laid: &Laid<'_>) -> Vec<Drift> {
    struct Named<'a> {
        count: usize,
        files: BTreeSet<usize>,
        /// The first place of each two files, with what it names.
        first: Vec<(Site, &'a str)>,
    }
    let bundle = laid.bundle;
    let mut named: BTreeMap<(&str, &str), Named<'_>> = BTreeMap::new();
    for reference in &laid.structure.references {
        let (Some(from), Some(to)) = (laid.owner[reference.from], laid.owner[reference.to]) else {
            continue;
        };
        if bundle.meets(from, to) {
            continue;
        }
        let named = named.entry((from, to)).or_insert_with(|| Named {
            count: 0,
            files: BTreeSet::new(),
            first: Vec::new(),
        });
        named.count += reference.count;
        named.files.insert(reference.from);
        let site = Site {
            file: laid.file(reference.from).path.clone(),
            line: reference.line,
            within: reference.within.clone(),
        };
        named.first.push((site, reference.name.as_str()));
    }
    let mut found = Vec::new();
    for ((from, to), mut named) in named {
        if laid.said(from, to) {
            continue;
        }
        (named.first).sort_by(|(one, _), (other, _)| {
            (one.file.as_str(), one.line).cmp(&(other.file.as_str(), other.line))
        });
        named.first.truncate(SITES_MOST);
        let first = named.first[0].1;
        let text = format!(
            "the code of {} uses the code of {}, {} in {}, first `{first}`, and `.ael/` has \
             no line from `{from}` to `{to}`. Add `uses` of `{to}` to `{from}`, or take the \
             dependency out of the code",
            laid.titled(from),
            laid.titled(to),
            count(named.count, "time"),
            count(named.files.len(), "file"),
        );
        let kind = DriftKind::UndeclaredDependency {
            from: from.to_owned(),
            to: to.to_owned(),
            times: named.count,
            files: named.files.len(),
            first: first.to_owned(),
        };
        let sites = named.first.into_iter().map(|(site, _)| site);
        let of = format!("{from}->{to}");
        found.push(finding(
            "undeclared-dependency",
            kind,
            &of,
            &[from, to],
            text,
            sites.collect(),
        ));
    }
    found
}

/// `count` of `what`, as `1 file` or `3 files`.
fn count(count: usize, what: &str) -> String {
    match count {
        1 => format!("1 {what}"),
        count => format!("{count} {what}s"),
    }
}

mod shell;

pub use self::shell::in_shell;

#[cfg(test)]
mod tests;
