//! The libraries of an AEL map, and the boxes that hold each.
//!
//! A library is a component whose role is `library`: code that is no
//! program of its own, and that several containers link. `.ael/` says it
//! under the component its holders are under, as AEL has one parent, and
//! nothing lists who links it: that is read from the lines. A **holder**
//! of a library is a component beside it, itself no library, that has
//! components inside it, and inside which some component has a line to
//! or from the library, or to or from another library that reaches it by
//! lines from library to library, as what links one library links what
//! that one links.
//!
//! The map draws a library in the level of each of its holders, and not
//! in that of the component `.ael/` puts it under. So what a box is
//! drawn inside of is its AEL parent, but for a library, which is drawn
//! inside the holder it is opened under: [`Bundle::chain`] is the boxes
//! around a box as it is drawn so, and all that places or draws walks
//! that, or asks [`Held`] what stands for a library where none of its
//! holders is open.

use std::collections::{BTreeMap, BTreeSet};

use super::map::Said;
use super::read::{Bundle, C4Kind};

/// The libraries of a bundle, each with the boxes that hold it.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct Held<'b> {
    /// The holders of each library, by the library: none of one that is
    /// on the map nowhere.
    holders: BTreeMap<&'b str, BTreeSet<&'b str>>,
    /// The library each component of one is in, by the component: of a
    /// library, itself.
    within: BTreeMap<&'b str, &'b str>,
}

impl<'b> Held<'b> {
    /// The library the component `id` is, or is inside of.
    pub fn library_of(&self, id: &str) -> Option<&'b str> {
        self.within.get(id).copied()
    }

    pub fn is_library(&self, id: &str) -> bool {
        self.library_of(id) == Some(id)
    }

    /// The libraries, in the order of their ids.
    pub fn libraries(&self) -> impl Iterator<Item = &'b str> + '_ {
        self.holders.keys().copied()
    }

    /// The holders of `library`, in the order of their ids.
    pub fn holders(&self, library: &str) -> impl Iterator<Item = &'b str> + '_ {
        self.holders.get(library).into_iter().flatten().copied()
    }

    /// The libraries `holder` holds, in the order of their ids.
    pub fn held_by<'h>(&'h self, holder: &'h str) -> impl Iterator<Item = &'b str> + 'h {
        let holds = move |(library, holders): (&&'b str, &BTreeSet<&'b str>)| {
            holders.contains(holder).then_some(*library)
        };
        self.holders.iter().filter_map(holds)
    }

    /// The holder `library` is drawn under while the levels of `open`
    /// are open, if one of its holders is among them.
    pub fn under(&self, library: &str, open: &BTreeSet<&str>) -> Option<&'b str> {
        self.holders(library).find(|holder| open.contains(holder))
    }

    /// The holder the component `id` is drawn under while the levels of
    /// `open` are open: none of one in no library, and of one whose
    /// library is not drawn then.
    pub fn holder_of(&self, id: &str, open: &BTreeSet<&str>) -> Option<&'b str> {
        self.under(self.library_of(id)?, open)
    }
}

impl Bundle {
    /// Whether the role of the component `id` says it is a library.
    fn said_library(&self, id: &str) -> bool {
        (self.roles.get(id)).is_some_and(|role| role.role == C4Kind::Library)
    }

    /// The component `id` is inside of, if `.ael/` has it.
    fn parent(&self, id: &str) -> Option<&str> {
        let parent = self.components.get(id)?.parent.as_deref()?;
        self.components
            .get_key_value(parent)
            .map(|(id, _)| id.as_str())
    }

    /// Why the component `id`, whose role says it is a library, is not
    /// drawn as one, if it is not: one that is external, in no
    /// component, or inside a library is drawn as any other component.
    fn no_library(&self, id: &str) -> Option<String> {
        let component = self.components.get(id)?;
        if component.external {
            return Some(format!(
                "`{id}` is said a library and external: a library is code of the project's \
                 own, so it is drawn as a system outside. Give it the role `external`, or take \
                 `external` from the component"
            ));
        }
        if self.parent(id).is_none() {
            return Some(format!(
                "`{id}` is said a library and is inside no component, so it is drawn as a \
                 system of its own. Say its `parent`, the system whose containers link it"
            ));
        }
        let around = self.outwards(id).skip(1);
        let library = around.into_iter().find(|at| self.said_library(at))?;
        Some(format!(
            "`{id}` is said a library inside the library `{library}`, so it is drawn as a \
             component of `{library}`. Take the role from it, or say the `parent` of \
             `{library}` as its own"
        ))
    }

    /// The libraries of the bundle, each with its holders, by `lines`,
    /// the lines it says.
    pub(super) fn held<'b>(&'b self, lines: &[Said<'b>]) -> Held<'b> {
        let libraries: BTreeSet<&str> = (self.roles.keys().map(String::as_str))
            .filter(|id| self.said_library(id) && self.components.contains_key(*id))
            .filter(|id| self.no_library(id).is_none())
            .collect();
        let mut within: BTreeMap<&str, &str> = BTreeMap::new();
        for id in self.components.keys() {
            let library = self.outwards(id).find(|at| libraries.contains(at));
            if let Some(library) = library {
                within.insert(id, library);
            }
        }
        let library_of = |id: &str| within.get(id).copied();
        // What links a library links what it has a line to: the
        // libraries that reach each, by such lines.
        let mut reach: BTreeMap<&str, BTreeSet<&str>> = (libraries.iter())
            .map(|library| (*library, BTreeSet::from([*library])))
            .collect();
        let carried: Vec<(&str, &str)> = (lines.iter())
            .flat_map(|said| {
                let ends = library_of(said.from).zip(library_of(said.to));
                let back = ends.filter(|_| said.both).map(|(from, to)| (to, from));
                ends.into_iter().chain(back)
            })
            .filter(|(from, to)| from != to)
            .collect();
        loop {
            let mut more = false;
            for (from, to) in &carried {
                let reaching = reach[from].clone();
                let reached = reach.get_mut(to).expect("each library reaches itself");
                let before = reached.len();
                reached.extend(reaching);
                more |= reached.len() > before;
            }
            if !more {
                break;
            }
        }
        let mut holders: BTreeMap<&str, BTreeSet<&str>> = BTreeMap::new();
        for library in &libraries {
            let held = holders.entry(library).or_default();
            let beside = self.parent(library);
            for said in lines {
                for (end, other) in [(said.from, said.to), (said.to, said.from)] {
                    let reaches = library_of(other).is_some_and(|at| reach[library].contains(at));
                    if !reaches || library_of(end).is_some() {
                        continue;
                    }
                    let holder = (self.outwards(end)).find(|at| self.parent(at) == beside);
                    held.extend(holder.filter(|at| self.holds(at, &libraries)));
                }
            }
        }
        Held { holders, within }
    }

    /// Whether the component `id` has components of its own inside it,
    /// of which none is of `libraries`: one with none opens on the types
    /// of its own code, and holds no library.
    fn holds(&self, id: &str, libraries: &BTreeSet<&str>) -> bool {
        self.inside(id).any(|part| !libraries.contains(part))
    }

    /// What is wrong with the libraries the roles say: each that is not
    /// drawn as one, and each that no box holds, which is on the map
    /// nowhere.
    pub(super) fn library_problems(&self) -> Vec<String> {
        let held = self.held(&self.lines());
        let said = self.roles.keys().filter(|id| self.said_library(id));
        let mut problems: Vec<String> = said.filter_map(|id| self.no_library(id)).collect();
        let libraries: BTreeSet<&str> = held.libraries().collect();
        for library in held
            .libraries()
            .filter(|at| held.holders(at).next().is_none())
        {
            let beside = self.parent(library);
            let could: Vec<String> = (self.components.keys())
                .filter(|at| self.parent(at) == beside && self.holds(at, &libraries))
                .map(|at| format!("`{at}`"))
                .collect();
            let how = if could.is_empty() {
                format!(
                    "No component beside it has components inside it, and one with none opens \
                     on its own types: give a container that links `{library}` its components, \
                     and have one of them say `uses` of `{library}`"
                )
            } else {
                format!(
                    "Have a component inside each container that links it, of {}, say `uses` \
                     of `{library}`",
                    could.join(", ")
                )
            };
            problems.push(format!(
                "the library `{library}` is on the map nowhere: no component of a container \
                 says it `uses` `{library}`, or has another line to it. {how}"
            ));
        }
        problems
    }

    /// The components drawn inside the component `id`: those `.ael/`
    /// says are inside it, but the libraries, and the libraries it
    /// holds.
    pub(super) fn parts<'b>(&'b self, held: &Held<'b>, id: &'b str) -> BTreeSet<&'b str> {
        let own = self.inside(id).filter(|part| !held.is_library(part));
        own.chain(held.held_by(id)).collect()
    }

    /// The component `id` and each box it is drawn inside of, where a
    /// library is drawn inside `holder`: the levels that are open while
    /// that of `id` is.
    pub(super) fn chain<'b>(
        &'b self,
        held: &Held<'b>,
        id: &'b str,
        holder: Option<&'b str>,
    ) -> BTreeSet<&'b str> {
        let library = held.library_of(id);
        let mut chain: BTreeSet<&str> = (self.outwards(id))
            .take_while(|at| held.library_of(at) == library)
            .collect();
        chain.extend(
            library
                .and(holder)
                .into_iter()
                .flat_map(|at| self.outwards(at)),
        );
        chain
    }

    /// What stands for the component `id` while the levels of `open` are
    /// open and its library, if it is in one, is drawn among them:
    /// itself, or the outermost box it is drawn inside of that is drawn
    /// then. None for one of `open`, which is drawn as its level.
    fn stands_drawn<'b>(
        &'b self,
        held: &Held<'b>,
        id: &'b str,
        open: &BTreeSet<&str>,
    ) -> Option<&'b str> {
        let library = held.library_of(id);
        let drawn = |at: &&str| {
            Some(*at) == library || self.parent(at).is_none_or(|parent| open.contains(parent))
        };
        let stands = self.outwards(id).find(drawn)?;
        (!open.contains(stands)).then_some(stands)
    }

    /// What stands for the component `id` while the levels of `open` are
    /// open (see [`Self::stands_drawn`]): of a library that is drawn
    /// under none of them, and of what is inside one, each of its
    /// holders, or what stands for that.
    fn stands<'b>(&'b self, held: &Held<'b>, id: &'b str, open: &BTreeSet<&str>) -> Vec<&'b str> {
        match held.library_of(id) {
            Some(library) if held.under(library, open).is_none() => {
                let holders = held.holders(library);
                let stand: BTreeSet<&str> = holders
                    .filter_map(|holder| self.stands_drawn(held, holder, open))
                    .collect();
                stand.into_iter().collect()
            }
            _ => self.stands_drawn(held, id, open).into_iter().collect(),
        }
    }

    /// The ends `said` is drawn between while the levels of `open` are
    /// open, by what stands for its two: none of a line that is drawn at
    /// no level then.
    ///
    /// A line between a library and a component of one of its holders is
    /// inside that holder, and drawn under it alone. One between two
    /// libraries is drawn where both are. One between a library and what
    /// is outside every holder is drawn from the library under each
    /// holder, and from each holder where the library is not drawn.
    pub(super) fn ends<'b>(
        &'b self,
        held: &Held<'b>,
        said: &Said<'b>,
        open: &BTreeSet<&str>,
    ) -> Vec<(&'b str, &'b str)> {
        let libraries = (held.library_of(said.from), held.library_of(said.to));
        let here = |library: &str| held.under(library, open).is_some();
        let leaves = match libraries {
            (None, None) => true,
            (Some(one), Some(other)) => here(one) && here(other),
            (Some(library), None) => self.leaves(held, library, said.to, open),
            (None, Some(library)) => self.leaves(held, library, said.from, open),
        };
        if !leaves {
            return Vec::new();
        }
        let (from, to) = (
            self.stands(held, said.from, open),
            self.stands(held, said.to, open),
        );
        let ends = from
            .iter()
            .flat_map(|from| to.iter().map(|to| (*from, *to)));
        ends.collect()
    }

    /// Whether a line between `library`, or what is inside it, and
    /// `other`, which is in no library, is drawn while the levels of
    /// `open` are open: one to a component beside the library, or inside
    /// one, only under that component, which holds the library.
    fn leaves(&self, held: &Held<'_>, library: &str, other: &str, open: &BTreeSet<&str>) -> bool {
        let beside = self.parent(library);
        let mut around = self.outwards(other);
        match around.find(|at| self.parent(at) == beside) {
            Some(links) => held.under(library, open) == Some(links),
            None => true,
        }
    }
}
