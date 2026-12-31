//! The words of the Map, which a contract's specification calls the
//! modules of its parts by: the module that is an actor goes by the id of
//! its component, or of one inside it, and the module that is a boundary
//! by the id of its interface, each in Quint's own case: `coding_agents`
//! is `CodingAgents`. So a run says no name that the Map does not, and a
//! module that is called so needs not be said to be the part.

use std::collections::BTreeSet;

use super::cards::Scope;
use super::quint::Spec;
use super::said::{Said, Stands};

/// The name of the module that `id`, an entity of the Map, is:
/// `daemon_wire` is `DaemonWire`.
pub(crate) fn module_of(id: &str) -> String {
    let parts = id.split(|letter: char| !letter.is_ascii_alphanumeric());
    let capital = |part: &str| {
        let mut letters = part.chars();
        let first = letters.next().map(|first| first.to_ascii_uppercase());
        first.into_iter().chain(letters).collect::<String>()
    };
    parts.map(capital).collect()
}

/// `said`, with each part it says no module of given the one of `spec`
/// that keeps a state and goes by the part's own name, where there is one.
pub fn settled(said: &Said, spec: &Spec) -> Said {
    let mut said = said.clone();
    let scope = Scope::of(spec);
    let main = said.main.clone();
    let there = |id: &str| Some(module_of(id)).filter(|name| scope.keeps_state_in(&main, name));
    for actor in &mut said.actors {
        if actor.module.is_none() && actor.role != Stands::Person {
            actor.module = there(&actor.id);
        }
    }
    let taken: BTreeSet<String> = said.part_modules().map(str::to_owned).collect();
    for boundary in &mut said.boundaries {
        if boundary.module.is_none() {
            boundary.module = there(&boundary.id).filter(|name| !taken.contains(name));
        }
    }
    said
}

/// What the Map calls the parts of a contract.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct Words {
    /// The components inside each actor, by the actor's id: of one inside
    /// two actors, those of the nearer.
    pub inside: Vec<(String, BTreeSet<String>)>,
}

impl Words {
    /// The modules that `said`, settled, has for its parts under a name the
    /// Map has not, and those of `spec` that keep a state in a run and go
    /// by the name of no part, nor of a component inside one.
    pub fn problems(&self, said: &Said, spec: &Spec) -> Vec<String> {
        let mut problems = Vec::new();
        for actor in &said.actors {
            let Some(module) = &actor.module else {
                continue;
            };
            let own = module_of(&actor.id);
            let within = self.inside.iter().find(|(id, _)| *id == actor.id);
            let inside = within.map(|(_, inside)| inside);
            if *module == own
                || inside.is_some_and(|all| all.iter().any(|id| module_of(id) == *module))
            {
                continue;
            }
            let or = match inside {
                Some(inside) if !inside.is_empty() => {
                    format!(", or by the id of a component inside `{}`", actor.id)
                }
                _ => String::new(),
            };
            problems.push(format!(
                "the module `{module}` is said to be the component `{}`, and the Map has no such \
                 name: call it `{own}`{or}",
                actor.id
            ));
        }
        for boundary in &said.boundaries {
            let own = module_of(&boundary.id);
            if let Some(module) = boundary.module.as_ref().filter(|module| **module != own) {
                problems.push(format!(
                    "the module `{module}` is said to be the interface `{}`, and the Map has no \
                     such name: call it `{own}`",
                    boundary.id
                ));
            }
        }
        let actors = said.actors.iter().map(|one| &one.id);
        let boundaries = said.boundaries.iter().map(|one| &one.id);
        let inside = self.inside.iter().flat_map(|(_, inside)| inside);
        let ids = actors.chain(boundaries).chain(inside);
        let mut known: BTreeSet<String> = ids.map(|id| module_of(id)).collect();
        // One said to be a part under another name is told of above.
        known.extend(said.part_modules().map(str::to_owned));
        let scope = Scope::of(spec);
        let runs = said.modules();
        let runs: Vec<&str> = runs.iter().map(|module| module.name).collect();
        // The names no module goes by yet.
        let actors = said.actors.iter();
        let actors = actors.filter(|one| one.role != Stands::Person && one.module.is_none());
        let boundaries = said.boundaries.iter().filter(|one| one.module.is_none());
        let ids = (actors.map(|one| &one.id)).chain(boundaries.map(|one| &one.id));
        let left: Vec<String> = ids.map(|id| format!("`{}`", module_of(id))).collect();
        for (module, own) in scope.keepers(&runs) {
            // A copy that has no part's name is told by its module's own.
            if !known.contains(module) && !known.contains(own) {
                problems.push(format!(
                    "the module `{module}` keeps a state, and is none of the contract's actors \
                     and boundaries: call it by the id of the one it is{}",
                    match left.as_slice() {
                        [] => String::new(),
                        left => format!(", as {}", left.join(", ")),
                    }
                ));
            }
        }
        problems
    }
}
