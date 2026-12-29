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
//! - a component with none inside it is of one responsibility: where it
//!   is of several, and the code has most of each in modules of its
//!   own,
//!   `.ael/` does not follow it with components inside
//!   ([`DriftKind::UnsplitSubmodules`]);
//! - a component whose code names the code of another has a line to it
//!   ([`DriftKind::UndeclaredDependency`]).
//!
//! The code's grain is where `.ael/` shows the code as it is, and the
//! code itself mixes what is apart: there is nothing for `.ael/` to
//! follow until the code changes ([`GRAIN`]):
//!
//! - the components of a level are no peers, but hang together
//!   ([`GrainKind::CrowdedLevel`]);
//! - a component with none inside it is of several responsibilities, and
//!   one module mixes them
//!   ([`GrainKind::MixedResponsibilities`]).
//!
//! Neither is told by how much there is: a schema of many types and a
//! catalog of many components are read as one thing (see [`bloat`]).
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
use cox_map::generated::found::{
    Counted, Crowding, Drift, DriftKind, Finding, Grain, GrainKind, Responsibility, Site,
};
use cox_map::generated::{Card, Generated, NodeKind};

pub(crate) use self::bloat::crowding;
use self::bloat::{CARDS_LEAST, Cards};

use super::held::Held;
use super::read::Bundle;

/// How many places something found is told with, at most.
const SITES_MOST: usize = 5;

/// How many boxes a text names, at most, of those that use one thing or
/// hang together.
const NAMED_MOST: usize = 4;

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
const GRAIN: &[fn(&Laid<'_>) -> Vec<Grain>] = &[crowded, mixing];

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
    let mut laid = Laid {
        bundle,
        held: bundle.held(&bundle.lines()),
        mixes: Vec::new(),
        declared: declared(bundle),
        map,
        structure,
        owner: structure.files.iter().map(owner).collect(),
    };
    laid.mixes = laid.mixes();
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
    /// The components with none inside them that are of several
    /// responsibilities.
    mixes: Vec<Mix<'a>>,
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

    /// The components with none inside them that are of several
    /// responsibilities (see [`Cards::responsibilities`]).
    fn mixes(&self) -> Vec<Mix<'a>> {
        let component = |id: &str| {
            let (id, of) = self.bundle.components.get_key_value(id)?;
            (!of.external).then_some(id.as_str())
        };
        let cards = Cards::of(self.map, component);
        let mut mixes = Vec::new();
        for id in cards.owners().filter_map(component) {
            if !self.bundle.parts(&self.held, id).is_empty() {
                continue;
            }
            let found = cards.responsibilities(id);
            if found.is_empty() {
                continue;
            }
            let sites = found.iter().filter_map(|of| of.cards.first());
            let sites = sites.take(SITES_MOST).map(|card| lead(*card)).collect();
            let responsibilities: Vec<Responsibility> = found.iter().map(responsibility).collect();
            mixes.push(Mix {
                id,
                several: several(&responsibilities),
                responsibilities,
                sites,
            });
        }
        mixes
    }

    /// The components of the level `id` opens on, and which of them has
    /// code that names another's.
    fn level(&self, id: &'a str) -> (Vec<&'a str>, BTreeSet<(&'a str, &'a str)>) {
        let parts = self.bundle.parts(&self.held, id);
        let on = |owner: Option<&'a str>| {
            let mut around = self.bundle.outwards(owner?);
            around.find_map(|at| parts.get(at).copied())
        };
        let on: Vec<Option<&str>> = self.owner.iter().map(|owner| on(*owner)).collect();
        let lines = (self.structure.references.iter())
            .filter_map(|of| Some((on[of.from]?, on[of.to]?)))
            .collect();
        (parts.into_iter().collect(), lines)
    }

    /// `ids`, as a text names them: the first few by their titles, and
    /// how many more there are.
    fn few(&self, ids: &[String]) -> String {
        let title = |id: &String| {
            let node = self.map.nodes.get(id);
            node.map_or_else(|| id.clone(), |node| node.name.clone())
        };
        let mut told: Vec<String> = ids.iter().take(NAMED_MOST).map(title).collect();
        if ids.len() > NAMED_MOST {
            told.push(format!("{} more", ids.len() - NAMED_MOST));
        }
        listed(&told)
    }

    /// What each of the responsibilities `of` is, as a text tells them.
    fn told(&self, of: &[Responsibility]) -> String {
        let each = of.iter().map(|of| {
            let more = of.types + of.functions - 1;
            let around = match (of.callers.as_slice(), of.uses.as_slice()) {
                ([], []) => "reached by its routes alone".to_owned(),
                ([], uses) => format!("reached by its routes, which use {}", self.few(uses)),
                (callers, _) => format!("used by {}", self.few(callers)),
            };
            let modules = of.modules.iter();
            let modules = modules.map(|of| (of.name.as_str(), format!(" ({})", of.count)));
            let modules = named(modules, NAMED_MOST);
            format!("`{}` and {more} more, in {modules}, {around}", of.lead)
        });
        each.collect::<Vec<_>>().join("; ")
    }

    /// The top of the file at `at`.
    fn top(&self, at: usize) -> Site {
        Site {
            file: self.file(at).path.clone(),
            line: 1,
            within: String::new(),
        }
    }
}

/// A component with none inside it that is of several responsibilities.
struct Mix<'a> {
    id: &'a str,
    responsibilities: Vec<Responsibility>,
    /// The module that mixes one with the rest, if one does (see
    /// [`several`]).
    several: Option<String>,
    /// Where each starts.
    sites: Vec<Site>,
}

/// The module that keeps `responsibilities` from a box each, if one does,
/// as a box for each module would not part them: it has enough of two of
/// them to be of both itself ([`CARDS_LEAST`]), or most of one of them,
/// which has less than half in modules that have more of it than of any
/// other.
fn several(responsibilities: &[Responsibility]) -> Option<String> {
    let mut held: BTreeMap<&str, Vec<(usize, usize)>> = BTreeMap::new();
    for (at, of) in responsibilities.iter().enumerate() {
        for module in &of.modules {
            let held = held.entry(module.name.as_str()).or_default();
            held.push((module.count, at));
        }
    }
    let of_both = |held: &[(usize, usize)]| {
        let enough = held.iter().filter(|(count, _)| *count >= CARDS_LEAST);
        enough.count() > 1
    };
    if let Some((module, _)) = held.iter().find(|(_, held)| of_both(held)) {
        return Some((*module).to_owned());
    }
    let most = |module: &str| {
        let first = |(count, at): &(usize, usize)| (*count, std::cmp::Reverse(*at));
        held[module].iter().copied().max_by_key(first)
    };
    responsibilities.iter().enumerate().find_map(|(at, of)| {
        let count = |modules: &[&Counted]| modules.iter().map(|of| of.count).sum::<usize>();
        let (own, others): (Vec<&Counted>, Vec<&Counted>) = (of.modules.iter())
            .partition(|module| most(&module.name).is_some_and(|(_, first)| first == at));
        let first = others.first()?;
        (count(&own) < count(&others)).then(|| first.name.clone())
    })
}

/// What is told of the responsibility `of`.
fn responsibility(of: &bloat::Responsibility<'_>) -> Responsibility {
    let mut modules: BTreeMap<&str, usize> = BTreeMap::new();
    let mut types = 0;
    for card in &of.cards {
        let module = match card {
            Card::Type(ty) => &ty.module,
            Card::Function(free) => &free.module,
        };
        types += usize::from(matches!(card, Card::Type(_)));
        *modules.entry(module).or_default() += 1;
    }
    let mut modules = counted(modules.into_iter());
    modules.sort_by_key(|module| std::cmp::Reverse(module.count));
    let owned = |ids: &[&str]| ids.iter().map(|id| (*id).to_owned()).collect();
    let name = |card: &Card<'_>| match card {
        Card::Type(ty) => ty.name.clone(),
        Card::Function(free) => free.function.name.clone(),
    };
    Responsibility {
        lead: of.cards.first().map_or_default(name),
        modules,
        types,
        functions: of.cards.len() - types,
        callers: owned(&of.callers),
        uses: owned(&of.uses),
    }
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

/// Where `card` is defined.
fn lead(card: Card<'_>) -> Site {
    let (file, line) = match card {
        Card::Type(ty) => (&ty.file, ty.line),
        Card::Function(free) => (&free.function.file, free.function.line),
    };
    Site {
        file: file.clone(),
        line,
        within: String::new(),
    }
}

/// `names` as a text lists them: `a`, `a and b`, or `a, b and c`.
fn listed(names: &[String]) -> String {
    match names {
        [] => String::new(),
        [one] => one.clone(),
        [first @ .., last] => format!("{} and {last}", first.join(", ")),
    }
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

/// Each component with none inside it that is of several
/// responsibilities, most of each in modules of its own: the code is split, and
/// `.ael/` does not follow it. With where each starts.
fn unsplit(laid: &Laid<'_>) -> Vec<Drift> {
    let apart = laid.mixes.iter().filter(|mix| mix.several.is_none());
    let found = apart.map(|mix| {
        let id = mix.id;
        let text = format!(
            "{} is of {} responsibilities that hardly use one another, and the code has most of \
             each in modules of its own: {}. Declare a component inside `{id}` for each module",
            laid.titled(id),
            mix.responsibilities.len(),
            laid.told(&mix.responsibilities),
        );
        let kind = DriftKind::UnsplitSubmodules {
            responsibilities: mix.responsibilities.clone(),
        };
        let sites = mix.sites.clone();
        finding("unsplit-submodules", kind, id, &[id], text, sites)
    });
    found.collect()
}

/// Each level whose components hang together (see [`crowding`]): those
/// inside the box it opens, with the libraries the box holds. With the
/// box's own root and entry points, which the modules that are flat are
/// right under.
fn crowded(laid: &Laid<'_>) -> Vec<Grain> {
    let mut found = Vec::new();
    for id in laid.bundle.components.keys() {
        let (parts, lines) = laid.level(id);
        let crowding = crowding(&parts, lines);
        if crowding.is_empty() {
            continue;
        }
        let ways: Vec<String> = crowding.iter().map(|way| hangs(laid, way)).collect();
        let text = format!(
            "The {} components on the level of {} are no independent peers: {}. `.ael/` shows \
             the code as it is. In the code, gather those that work together under a module of \
             their own, or take out what makes them use one another, then have `.ael/` follow",
            parts.len(),
            laid.titled(id),
            ways.join("; "),
        );
        let entered = laid.beside(id).into_iter();
        let entered = entered.filter(|(_, module)| module.is_none());
        let sites = entered.map(|(at, _)| laid.top(at)).take(SITES_MOST);
        let kind = GrainKind::CrowdedLevel {
            parts: parts.len(),
            crowding,
        };
        let sites = sites.collect();
        found.push(finding("crowded-level", kind, id, &[id], text, sites));
    }
    found
}

/// How the components of a level hang together by `way`, in words.
fn hangs(laid: &Laid<'_>, way: &Crowding) -> String {
    match way {
        Crowding::Ring { parts } => format!(
            "{} of them use one another in a ring ({})",
            parts.len(),
            laid.few(parts)
        ),
        Crowding::Lateral {
            lines,
            among,
            shared,
        } => {
            let beside = match shared.as_slice() {
                [] => String::new(),
                shared => format!(
                    ", beside what much of the level uses or is used by ({})",
                    laid.few(shared)
                ),
            };
            format!("{among} of them have {lines} lines among themselves{beside}")
        }
        Crowding::Groups { groups } => {
            let groups = groups.iter().map(|group| format!("({})", laid.few(group)));
            let groups: Vec<String> = groups.collect();
            format!(
                "they fall into {} groups with little between them: {}",
                groups.len(),
                listed(&groups)
            )
        }
    }
}

/// Each component with none inside it that is of several
/// responsibilities that one module mixes. With where each starts.
fn mixing(laid: &Laid<'_>) -> Vec<Grain> {
    let found = laid.mixes.iter().filter_map(|mix| {
        let (id, module) = (mix.id, mix.several.as_ref()?);
        let text = format!(
            "{} is of {} responsibilities that hardly use one another: {}. `.ael/` shows the \
             code as it is: `{module}` mixes them. Split it along them in the code, then declare \
             a component for each",
            laid.titled(id),
            mix.responsibilities.len(),
            laid.told(&mix.responsibilities),
        );
        let kind = GrainKind::MixedResponsibilities {
            module: module.clone(),
            responsibilities: mix.responsibilities.clone(),
        };
        let sites = mix.sites.clone();
        Some(finding(
            "mixed-responsibilities",
            kind,
            id,
            &[id],
            text,
            sites,
        ))
    });
    found.collect()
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

mod bloat;
mod graph;
mod shell;

pub use self::shell::in_shell;

#[cfg(test)]
mod tests;
