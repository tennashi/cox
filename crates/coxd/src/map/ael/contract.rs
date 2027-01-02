//! A `QuintContract` of an AEL repository as a contract Cox reads: it is
//! written as a `contract.json` would say it, of the invariants its
//! `QuintCheck`s name, with a `model` of its actors, its boundaries and
//! its actions, so that all that reads a contract reads it the same. Its
//! folder is the one its Quint file is in, as `specs/quint/order`, where
//! the runs of its model are kept beside the specification.
//!
//! An actor is told from three places, the nearest first: what the
//! contract says of it, what its component's `C4Role` says, and the
//! component itself. A boundary or an action may name a component inside
//! an actor, as the container that answers: it is told of the actor that
//! component is inside of, which is what the Map draws the line to.

use std::collections::{BTreeMap, BTreeSet};

use serde::Serialize;

use super::MAP;
use super::map::literal;
use super::read::{Bundle, C4Kind, INSIDE, QuintContract, QuintLink, QuintUnverified};
use crate::contracts::contract::model::{
    Actor, Boundary, Evidence, In, LinkSaid, Move, Named, PairSaid, ReachIn, ReachSaid, Said,
    SpotSaid, Stands, StateDecl, UnverifiedSaid, Words,
};
use crate::contracts::refs::Ref;

/// A contract `.ael/` declares, written, or, with its id, why it is not.
pub(crate) type Declared = Result<Written, (String, Vec<String>)>;

/// A contract `.ael/` declares, written.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Written {
    /// The `QuintContract`'s id: the contract's name in its repository.
    pub id: String,
    /// The contract's folder, from the repository's.
    pub folder: String,
    /// What a `contract.json` of it would say.
    pub text: String,
    /// What is wrong with what `.ael/` says of it, which leaves it read:
    /// what was left out of it, and what `ael check` found.
    pub notes: Vec<String>,
    /// What the Map calls its parts, which its specification is to call
    /// their modules by: none of a repository that says its contracts by
    /// the schemas of its own `.ael/`, as before there was a package,
    /// whose modules go by any name.
    pub words: Option<Words>,
    /// The component that opens onto a second model of it, if it has one:
    /// that model is the contract of its id with [`INSIDE`] after it.
    pub inside: Option<String>,
    /// Whether it is such a second model: it is told with the contract it
    /// is of, and not beside it.
    pub inner: bool,
}

#[derive(Serialize)]
struct Whole<'c> {
    title: &'c str,
    #[serde(skip_serializing_if = "Option::is_none")]
    about: Option<&'c str>,
    map: &'c str,
    see: Vec<Ref>,
    paths: Vec<String>,
    invariants: Vec<Promise<'c>>,
    model: Said,
}

#[derive(Serialize)]
struct Promise<'c> {
    id: &'c str,
    says: &'c str,
}

/// The contracts of `bundle`, each written, or why it is not. The second
/// model of one is written after it, as a contract too; one whose second
/// model is not written is not either, for the reasons that one is not.
pub(crate) fn written(bundle: &Bundle) -> Vec<Declared> {
    // The runs of a model and its evidence are kept in the folder of its
    // specification, which two contracts would take from one another.
    let mut folders: BTreeMap<String, &str> = BTreeMap::new();
    let mut all: Vec<Declared> = Vec::new();
    for contract in &bundle.contracts {
        let outer = (contract.id.strip_suffix(INSIDE)).filter(|id| opens(bundle, id));
        let Some(id) = outer else {
            all.push(placed(bundle, contract, &mut folders));
            continue;
        };
        // It comes right after the one it is inside.
        let Some(outer) = all.last_mut().filter(|last| last.is_ok()) else {
            continue;
        };
        match placed(bundle, contract, &mut folders) {
            Ok(written) => all.push(Ok(Written {
                inner: true,
                ..written
            })),
            Err((_, problems)) => *outer = Err((id.to_owned(), problems)),
        }
    }
    all
}

/// Whether the contract `id` of `bundle` has a second model.
fn opens(bundle: &Bundle, id: &str) -> bool {
    let mut contracts = bundle.contracts.iter();
    contracts.any(|contract| contract.id == id && contract.inside.is_some())
}

/// `contract` written, with its folder kept in `folders` as its own.
fn placed<'b>(
    bundle: &'b Bundle,
    contract: &'b QuintContract,
    folders: &mut BTreeMap<String, &'b str>,
) -> Declared {
    let written = Writing::of(bundle, contract).written()?;
    if let Some(first) = folders.get(&written.folder) {
        let why = format!(
            "the QuintContract `{}` has its file in `{}`, the folder of the contract `{first}`: \
             each contract's specification is in a folder of its own",
            written.id, written.folder
        );
        return Err((written.id, vec![why]));
    }
    folders.insert(written.folder.clone(), &contract.id);
    Ok(written)
}

/// A contract as it is written.
struct Writing<'b> {
    bundle: &'b Bundle,
    contract: &'b QuintContract,
    /// The components that are its actors, in its order.
    actors: Vec<&'b str>,
    notes: Vec<String>,
}

impl<'b> Writing<'b> {
    fn of(bundle: &'b Bundle, contract: &'b QuintContract) -> Self {
        let known = |id: &&str| bundle.components.contains_key(*id);
        let actors = contract.actors.iter().map(|actor| actor.comp.id.as_str());
        Self {
            bundle,
            contract,
            actors: actors.filter(known).collect(),
            notes: Vec::new(),
        }
    }

    /// The actor that stands for the component `id`: itself, or the
    /// nearest component it is inside of that is an actor.
    fn actor_of(&self, id: &str) -> Option<&'b str> {
        let mut outwards = self.bundle.outwards(id);
        let found = outwards.find_map(|at| self.actors.iter().find(|actor| **actor == at));
        found.copied()
    }

    /// The end `id` of `what`, as the contract's actors have it: none of
    /// one that is in no actor, which is told, as `what` is then left
    /// out of the contract.
    fn end(&mut self, what: &str, id: &str) -> Option<String> {
        if let Some(actor) = self.actor_of(id) {
            return Some(actor.to_owned());
        }
        self.notes.push(format!(
            "{what} names `{id}`, which is no actor of the contract `{}` and inside none, and \
             is left out: name its component, or one it is inside of, among `actors`",
            self.contract.id
        ));
        None
    }

    /// The action `name` between the actors its ends are inside of, of
    /// `boundary` unless it says another; none of one with an end in no
    /// actor.
    fn a_move(&mut self, name: &str, said: &Move, boundary: Option<&str>) -> Option<Move> {
        let what = format!("the action `{name}`");
        let from = match &said.from {
            Some(id) => Some(self.end(&what, id)?),
            None => None,
        };
        let to = match &said.to {
            Some(id) => Some(self.end(&what, id)?),
            None => None,
        };
        let default = boundary.map(str::to_owned);
        Some(Move {
            from,
            to,
            boundary: said.boundary.clone().or(default),
            ..said.clone()
        })
    }

    fn actors(&self) -> Vec<Actor> {
        let actors = self.contract.actors.iter().filter_map(|said| {
            let id = said.comp.id.as_str();
            let component = self.bundle.components.get(id)?;
            let role = self.bundle.roles.get(id);
            Some(Actor {
                id: id.to_owned(),
                name: component.title.clone(),
                module: (said.module.clone())
                    .or_else(|| role.and_then(|role| role.quint_module.clone())),
                map: Some(id.to_owned()),
                role: match self.bundle.c4(id) {
                    C4Kind::Person => Stands::Person,
                    C4Kind::External => Stands::Outside,
                    C4Kind::System | C4Kind::Container | C4Kind::Library => Stands::System,
                },
                states: own_or(&said.states, role.map(|role| &role.states)),
                observes: own_or(&said.observes, role.map(|role| &role.observes)),
                faults: own_or(&said.faults, role.map(|role| &role.faults)),
                note: said
                    .note
                    .clone()
                    .or_else(|| role.and_then(|role| role.note.clone())),
            })
        });
        actors.collect()
    }

    /// Its boundaries, each between the actors its ends are inside of,
    /// and the actions they say, by name.
    fn boundaries(&mut self) -> (Vec<Boundary>, BTreeMap<String, Move>) {
        let mut boundaries = Vec::new();
        let mut actions = BTreeMap::new();
        for said in &self.contract.boundaries {
            let named = &said.interface;
            let Some(profile) = self.bundle.boundaries.get(&named.id) else {
                self.notes.push(format!(
                    "the contract `{}` names the boundary `{}`, which has no BoundaryProfile: \
                     say one of that interface",
                    self.contract.id, named.id
                ));
                continue;
            };
            let what = format!("the BoundaryProfile of `{}`", named.id);
            let from = self.end(&what, &profile.from_comp.id);
            let to = self.end(&what, &profile.to_comp.id);
            let (Some(from), Some(to)) = (from, to) else {
                continue;
            };
            if from == to {
                self.notes.push(format!(
                    "the contract `{}` names the boundary `{}`, and both its ends are inside \
                     the actor `{from}`: it is left out. Name the components it is between \
                     among `actors`",
                    self.contract.id, named.id
                ));
                continue;
            }
            let grounds = |of: &str| profile.evidence.get(of).cloned();
            let evidence = Evidence {
                direction: grounds("direction"),
                sync: grounds("sync"),
                irreversible: grounds("irreversible"),
            };
            for (name, said) in said.actions.as_ref().unwrap_or(&profile.actions) {
                if let Some(action) = self.a_move(name, said, Some(&named.id)) {
                    actions.insert(name.clone(), action);
                }
            }
            boundaries.push(Boundary {
                id: named.id.clone(),
                map: Some([from.clone(), to.clone()]),
                from,
                to,
                direction: profile.direction,
                sync: profile.sync,
                irreversible: profile.irreversible,
                flight: said.flight,
                correlation: profile.correlation.clone(),
                protocol: profile.protocol.clone(),
                module: profile.quint_module.clone(),
                states: own_or(&said.states, Some(&profile.states)),
                evidence: (evidence != Evidence::default()).then_some(evidence),
                faults: own_or(&said.faults, Some(&profile.faults)),
            });
        }
        (boundaries, actions)
    }

    /// The globs' folders of the code its invariants are about: of each
    /// component they are in scope of, or of those inside it when it
    /// owns none itself.
    fn paths(&self, invariants: &[&str]) -> Vec<String> {
        let bundle = self.bundle;
        let mut components: BTreeSet<&str> = BTreeSet::new();
        let scope = (invariants.iter()).filter_map(|id| bundle.invariants.get(*id));
        for key in scope.flat_map(|invariant| &invariant.scope) {
            let of = match key.kind.as_str() {
                "component" => Some(key.id.as_str()),
                "state" => bundle
                    .states
                    .get(&key.id)
                    .map(|state| state.component.as_str()),
                "operation" => (bundle.operations.get(&key.id)).map(|of| of.component.as_str()),
                _ => None,
            };
            components.extend(of);
        }
        let mut paths = BTreeSet::new();
        let mut look: Vec<&str> = components.into_iter().collect();
        let mut looked = BTreeSet::new();
        while let Some(id) = look.pop() {
            let Some(component) = bundle.components.get(id).filter(|_| looked.insert(id)) else {
                continue;
            };
            if component.external {
                continue;
            }
            if component.owns.is_empty() {
                look.extend(bundle.inside(id));
            }
            for glob in &component.owns {
                let folder = literal(glob);
                let folder = match folder.rfind('/') {
                    Some(end) if folder.len() < glob.len() => &folder[..end],
                    _ => folder,
                };
                if !folder.is_empty() {
                    paths.insert(folder.to_owned());
                }
            }
        }
        paths.into_iter().collect()
    }

    /// The contract, written; or, with its id, why it is not.
    #[expect(clippy::too_many_lines, reason = "one contract, a part after another")]
    fn written(mut self) -> Declared {
        let (bundle, contract) = (self.bundle, self.contract);
        let Some((folder, file)) = contract.file.rsplit_once('/') else {
            let why = format!(
                "the QuintContract `{}` has the file `{}`, which is in no folder: a contract's \
                 specification is in a folder of its own, where the runs of its model are kept",
                contract.id, contract.file
            );
            return Err((contract.id.clone(), vec![why]));
        };
        let outside = folder.starts_with('/') || folder.split('/').any(|part| part == "..");
        let wrong = crate::contracts::contract::id_wrong(&contract.id).or_else(|| {
            outside.then(|| {
                format!(
                    "the QuintContract `{}` has the file `{}`, which is not in the repository: \
                     write it from the repository's folder",
                    contract.id, contract.file
                )
            })
        });
        if let Some(why) = wrong {
            return Err((contract.id.clone(), vec![why]));
        }
        let actors = self.actors();
        let (boundaries, mut actions) = self.boundaries();
        for (name, said) in &contract.actions {
            match self.a_move(name, said, None) {
                Some(action) => actions.insert(name.clone(), action),
                // What a boundary said of it is of another action then.
                None => actions.remove(name),
            };
        }
        // An action of a boundary that is left out is the contract's alone.
        for action in actions.values_mut() {
            let of = action.boundary.as_deref();
            if of.is_some_and(|of| boundaries.iter().all(|boundary| boundary.id != of)) {
                action.boundary = None;
            }
        }

        let mut invariants: Vec<&str> = Vec::new();
        let mut properties = BTreeMap::new();
        let mut reaches = BTreeMap::new();
        let mut unverified = Vec::new();
        // What a check may say it observes: what an actor or a boundary
        // of the contract says it observes, by its name or by its val, or
        // holds.
        let mut seen: BTreeSet<&str> = BTreeSet::new();
        for actor in &actors {
            seen.extend(actor.observes.iter().map(|observes| observes.name.as_str()));
            seen.extend(
                actor
                    .observes
                    .iter()
                    .filter_map(|observes| observes.variable.as_deref()),
            );
            seen.extend(actor.states.iter().map(StateDecl::var));
        }
        for boundary in &boundaries {
            seen.extend(boundary.states.iter().map(StateDecl::var));
        }
        for check in bundle
            .checks
            .iter()
            .filter(|check| check.contract == contract.id)
        {
            let id = check.target.id.as_str();
            let Some(invariant) = bundle.invariants.get(id) else {
                continue;
            };
            if invariants.contains(&id) {
                self.notes.push(format!(
                    "two QuintChecks of `{id}` name the contract `{}`: the first stands",
                    contract.id
                ));
                continue;
            }
            invariants.push(id);
            properties.insert(id.to_owned(), check.val.clone());
            let reach = |val: &String| {
                ReachSaid::In(ReachIn {
                    val: val.clone(),
                    scene: contract.main.clone(),
                })
            };
            reaches.insert(id.to_owned(), check.reaches.iter().map(reach).collect());
            for observes in &check.observes {
                // As `Module::name` too, by its name alone.
                let name = observes.rsplit("::").next().unwrap_or(observes);
                if !seen.contains(observes.as_str()) && !seen.contains(name) {
                    self.notes.push(format!(
                        "the QuintCheck of `{id}` observes `{observes}`, which no actor or \
                         boundary of the contract `{}` says it observes or holds",
                        contract.id
                    ));
                }
            }
            // A gap the contract says too is told once, as the contract
            // says it, which has its id and its note.
            let said_too = |gap: &&String| {
                let of_it = |said: &&QuintUnverified| said.invariant.id == id;
                (contract.unverified.iter().filter(of_it)).any(|said| same_gap(gap, said))
            };
            let gaps = invariant.gaps.iter().filter(|gap| !said_too(gap));
            unverified.extend(gaps.map(|gap| UnverifiedSaid {
                property: id.to_owned(),
                says: gap.clone(),
                note: None,
                gap_id: None,
            }));
        }
        if invariants.is_empty() {
            self.notes.push(format!(
                "no QuintCheck names the contract `{}`: it promises nothing until one does",
                contract.id
            ));
        }
        for said in &contract.unverified {
            if !invariants.contains(&said.invariant.id.as_str()) {
                self.notes.push(format!(
                    "the contract `{}` says `{}` is not verified, and no QuintCheck of that \
                     invariant names the contract",
                    contract.id, said.invariant.id
                ));
                continue;
            }
            unverified.push(UnverifiedSaid {
                property: said.invariant.id.clone(),
                says: said.says.clone(),
                note: said.note.clone(),
                gap_id: said.gap_id.clone(),
            });
        }

        let pairs = contract.pairs.iter().map(|pair| PairSaid {
            id: pair.id.clone(),
            symbols: pair.symbols.clone(),
            code: pair.code.as_ref().map(|code| Named {
                name: code.name.clone(),
                kind: code.kind.clone(),
            }),
            says: pair.says.clone(),
            why: pair.why.clone(),
            links: pair.links.iter().map(link).collect(),
            ..PairSaid::default()
        });
        let assumptions = contract.assumptions.iter().map(|taken| PairSaid {
            id: taken.id.clone(),
            symbols: taken.symbols.clone(),
            says: taken.says.clone(),
            why: taken.why.clone(),
            state: taken.state,
            links: taken.links.iter().map(link).collect(),
            ..PairSaid::default()
        });
        let model = Said {
            file: file.to_owned(),
            main: contract.main.clone(),
            scenes: Vec::new(),
            properties,
            reaches,
            pairs: pairs.collect(),
            assumptions: assumptions.collect(),
            observed: Vec::new(),
            stores: Vec::new(),
            outside: Vec::new(),
            unverified,
            contrasts: Vec::new(),
            checker: Some(contract.checker),
            actors,
            boundaries,
            actions,
            shared: Vec::new(),
        };
        let whole = Whole {
            title: &contract.title,
            about: contract.about.as_deref(),
            map: MAP,
            see: (self.actors.iter())
                .map(|actor| Ref::Node((*actor).to_owned()))
                .collect(),
            paths: self.paths(&invariants),
            invariants: (invariants.iter())
                .map(|id| Promise {
                    id,
                    says: &bundle.invariants[*id].statement,
                })
                .collect(),
            model,
        };
        let text = serde_json::to_string_pretty(&whole)
            .map_err(|error| (contract.id.clone(), vec![error.to_string()]))?;
        let found = self.found(&invariants);
        let words = bundle.packaged.then(|| self.words());
        Ok(Written {
            id: contract.id.clone(),
            folder: folder.to_owned(),
            text,
            notes: [bundle.problems.clone(), self.notes, found].concat(),
            words,
            inside: contract.inside.as_ref().map(|inside| inside.of.id.clone()),
            inner: false,
        })
    }

    /// What is inside each of its actors, by the nearest actor.
    fn words(&self) -> Words {
        let inside = self.actors.iter().map(|actor| {
            let all = self.bundle.components.keys();
            let ours = all.filter(|id| id != actor && self.actor_of(id) == Some(actor));
            ((*actor).to_owned(), ours.cloned().collect())
        });
        Words {
            inside: inside.collect(),
        }
    }

    /// What `ael check` found wrong with what the contract is of: its
    /// invariants, the components of its actors, and its boundaries.
    fn found(&self, invariants: &[&str]) -> Vec<String> {
        let ours = |entity: &super::read::Key| match entity.kind.as_str() {
            "invariant" => invariants.contains(&entity.id.as_str()),
            "interface" => {
                (self.contract.boundaries.iter()).any(|said| said.interface.id == entity.id)
            }
            "component" => self.actor_of(&entity.id).is_some(),
            _ => false,
        };
        let found = self
            .bundle
            .diagnostics
            .iter()
            .filter(|found| found.entity.as_ref().is_some_and(ours));
        found
            .map(|found| {
                format!(
                    "ael check: {} ({}): {}",
                    found.rule, found.severity, found.message
                )
            })
            .collect()
    }
}

/// Whether `gap`, the reason of a gap in the binding of an invariant, is
/// what `said` says is not verified of it: the reason names the id of
/// `said`, as a binding has no id of its own to give, or says the same.
fn same_gap(gap: &str, said: &QuintUnverified) -> bool {
    let named = |id: &String| {
        let words = gap.split(|letter: char| !(letter.is_alphanumeric() || "_-".contains(letter)));
        !id.is_empty() && words.into_iter().any(|word| word == id)
    };
    gap.trim() == said.says.trim() || said.gap_id.as_ref().is_some_and(named)
}

/// What the contract says of an actor or a boundary, or, where it says
/// nothing, what the role of the actor's component or the boundary's
/// profile says.
fn own_or<T: Clone>(own: &[T], shared: Option<&Vec<T>>) -> Vec<T> {
    match shared {
        Some(shared) if own.is_empty() => shared.clone(),
        _ => own.to_vec(),
    }
}

fn link(said: &QuintLink) -> LinkSaid {
    let spot = |spot: &super::read::QuintSpot| match &spot.within {
        Some(within) => SpotSaid::In(In {
            within: within.clone(),
            has: spot.has.clone(),
        }),
        None => SpotSaid::Text(spot.has.clone()),
    };
    LinkSaid {
        says: said.says.clone(),
        quint: said.quint.iter().map(spot).collect(),
        code: said.code.clone(),
        note: said.note.clone(),
        gap: said.gap,
        role: said.role,
        gap_id: said.gap_id.clone(),
        ..LinkSaid::default()
    }
}
