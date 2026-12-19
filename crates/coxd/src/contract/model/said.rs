//! What a contract says of its Quint model: which definitions stand for
//! which lines of the code, what the model takes for granted, and how a
//! test sees what it speaks of. A contract with a specification of its
//! own writes it as `model`; one of a pattern alone has it made of its
//! switches, in the same form, so that a page is told both alike.

use std::collections::{BTreeMap, BTreeSet};

use serde::{Deserialize, Serialize};

use super::super::table::path_wrong;
use crate::refs::Ref;

#[derive(Clone, Debug, PartialEq, Eq, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct Said {
    /// The specification, in the contract's folder.
    pub file: String,
    /// The module that is run: the one that gives every constant a value.
    pub main: String,
    /// The modules that are run beside `main`, each for one thing that
    /// may happen, so that what breaks a property in one is not hidden
    /// by what breaks it in another.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub scenes: Vec<Scene>,
    /// Which `val` says each invariant of the contract, by its id.
    #[serde(default)]
    pub properties: BTreeMap<String, String>,
    /// The `val`s that say a state a property speaks of, by the
    /// property's id: one that holds where a run comes to none of them
    /// may hold only because nothing happened.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub reaches: BTreeMap<String, Vec<Reach>>,
    /// Our own code.
    #[serde(default)]
    pub pairs: Vec<Pair>,
    /// What is taken for granted of libraries and of what is around.
    #[serde(default)]
    pub assumptions: Vec<Pair>,
    #[serde(default)]
    pub observed: Vec<Observed>,
    /// Where the code keeps what the model has as its variables.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub stores: Vec<Store>,
    /// What the code does to an object that the model has no action for.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub outside: Vec<Outside>,
    /// What no run of the model or of the code tells of a property.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub unverified: Vec<Unverified>,
    /// Where an operation looks at less, or at more, than a property.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub contrasts: Vec<Contrast>,
    /// What looks for a run that breaks a property. Left out, it is the
    /// simulator, unless a property is a `temporal`, which only a search
    /// of every state tells of.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub checker: Option<Checker>,
    /// The boxes the model is of: our system, what is outside it, and
    /// the people at it.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub actors: Vec<Actor>,
    /// Where two of `actors` talk, and how that is broken on purpose.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub boundaries: Vec<Boundary>,
    /// What a page says of an action of a run, by the action's name:
    /// between which of `actors` it goes, and what it is.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub actions: BTreeMap<String, Move>,
}

/// What looks for a run that breaks a property.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Checker {
    /// Quint's simulator: random runs, of which none may break what
    /// another would.
    Sim,
    /// TLC: every state the model comes to.
    Tlc,
}

/// A box of the model.
#[derive(Clone, Debug, PartialEq, Eq, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct Actor {
    pub id: String,
    pub name: String,
    /// The module of the specification that is it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub module: Option<String>,
    /// The node of the Map that is it, by id.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub map: Option<String>,
    pub role: Stands,
    /// The variables that are its state to those who use it: what it
    /// keeps beside them is not shown.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub states: Vec<String>,
    /// What is seen of it from outside, which a property is said by.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub observes: Vec<Observes>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub note: Option<String>,
}

/// What an actor is to the system the contract is of.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Stands {
    /// Ours.
    System,
    /// Another system, or a device.
    Outside,
    /// Fingers and eyes: no boundary is drawn to one.
    Person,
}

/// Something seen of an actor from outside.
#[derive(Clone, Debug, PartialEq, Eq, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct Observes {
    pub name: String,
    /// The variable that is it, when one is.
    #[serde(default, rename = "var", skip_serializing_if = "Option::is_none")]
    pub variable: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub says: Option<String>,
}

/// Where two actors talk.
#[derive(Clone, Debug, PartialEq, Eq, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct Boundary {
    pub id: String,
    /// The actors, by id.
    pub from: String,
    pub to: String,
    /// The line of the Map that is it, by the nodes it is from and to.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub map: Option<[String; 2]>,
    pub direction: Direction,
    pub sync: Sync,
    /// What crosses it cannot be taken back, as paper printed.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub irreversible: bool,
    /// Who tells an answer's request.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub correlation: Option<String>,
    /// What is asked and answered over it.
    pub protocol: String,
    #[serde(default)]
    pub faults: Vec<Fault>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Direction {
    OneWay,
    Both,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Sync {
    Sync,
    Async,
}

/// A way a boundary breaks.
#[derive(Clone, Debug, PartialEq, Eq, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct Fault {
    pub id: String,
    pub name: String,
    pub status: Injected,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub detail: Option<String>,
    /// The actions that answer it: that one is there shows that it was
    /// thought of.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub handled_by: Vec<String>,
}

/// Whether the model breaks a boundary so.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Injected {
    Active,
    /// In some of the ways it may happen.
    Partial,
    Off,
}

/// What a page says of an action of a run.
#[derive(Clone, Debug, Default, PartialEq, Eq, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct Move {
    /// The actors it goes between, by id. Left out, they are those
    /// whose variables it changes.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub from: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub to: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub role: Option<Moves>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub label: Option<String>,
}

/// What an action is in a run.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Moves {
    /// Our system does it.
    System,
    /// What is outside does it, as it is to.
    External,
    /// A boundary breaks.
    Fault,
    /// Our system answers something wrongly.
    Bad,
}

/// A module of the specification that is run beside the main one.
#[derive(Clone, Debug, PartialEq, Eq, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct Scene {
    pub module: String,
    /// What happens in it. Left out, it is called by its module.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub says: Option<String>,
}

impl Scene {
    pub fn says(&self) -> &str {
        self.says.as_deref().unwrap_or(&self.module)
    }
}

/// A state a property speaks of, by its `val`.
#[derive(Clone, Debug, PartialEq, Eq, Deserialize, Serialize)]
#[serde(untagged)]
pub(crate) enum Reach {
    /// Looked for in each module the property holds in.
    Val(String),
    In(ReachIn),
}

/// A state looked for in one module alone, whether the property holds
/// there or not: one that breaks in general may still be kept by the
/// run that shows what it speaks of.
#[derive(Clone, Debug, PartialEq, Eq, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct ReachIn {
    pub val: String,
    /// The module, which is `main` or one of `scenes`.
    pub scene: String,
}

impl Reach {
    pub fn val(&self) -> &str {
        match self {
            Self::Val(val) => val,
            Self::In(of) => &of.val,
        }
    }

    pub fn scene(&self) -> Option<&str> {
        match self {
            Self::Val(_) => None,
            Self::In(of) => Some(&of.scene),
        }
    }

    /// Whether a run that comes to it is looked for in `module`, which
    /// its property holds in if `held`.
    pub fn sought_in(&self, module: &str, held: bool) -> bool {
        self.scene().map_or(held, |scene| scene == module)
    }
}

/// Definitions of the specification, and the code they stand for.
#[derive(Clone, Debug, Default, PartialEq, Eq, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct Pair {
    pub id: String,
    /// The definitions, or a field of a type, as `Order.intent`.
    pub symbols: Vec<String>,
    /// What the code calls it.
    #[serde(default)]
    pub code: Option<Named>,
    #[serde(default)]
    pub says: Option<String>,
    #[serde(default)]
    pub why: Option<String>,
    /// Where it is on the Map.
    #[serde(default)]
    pub see: Vec<Ref>,
    #[serde(default)]
    pub links: Vec<Link>,
    /// The switches of the pattern it decides.
    #[serde(default)]
    pub switches: Vec<String>,
    /// The scenarios of the pattern it decides, beside those of its
    /// switches.
    #[serde(default)]
    pub scenarios: Vec<String>,
    /// Of an assumption, why no change of the code tells that it fails.
    #[serde(default)]
    pub state: Option<Taken>,
    /// How a test has it.
    #[serde(default)]
    pub test: Option<String>,
    /// What a page calls the operations it is of.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub role: Option<String>,
    /// The object that its operations are of first.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub object: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct Named {
    pub name: String,
    #[serde(default, rename = "type", skip_serializing_if = "Option::is_none")]
    pub kind: Option<String>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Taken {
    /// Nobody tried it on the real thing.
    Unconfirmed,
    /// A test puts something else in its place.
    Substituted,
}

/// One thing, as the specification and as the code say it.
#[derive(Clone, Debug, Default, PartialEq, Eq, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct Link {
    pub says: String,
    #[serde(default)]
    pub quint: Vec<Spot>,
    #[serde(default)]
    pub code: Vec<Place>,
    #[serde(default)]
    pub note: Option<String>,
    #[serde(default)]
    pub tag: Option<String>,
    /// The code has nothing for it.
    #[serde(default)]
    pub gap: bool,
    /// What of the pair it is of, when not all.
    #[serde(default)]
    pub symbols: Vec<String>,
    /// What the code of it is to the model.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub role: Option<Role>,
    /// The gap it is, as the contract numbers them.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub gap_id: Option<String>,
    /// The one of `stores` it goes through.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub store: Option<String>,
}

/// What the code of a link is to the model.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Role {
    /// It asks for what the model asks for before an operation.
    Precondition,
    /// It changes what the operation changes.
    Result,
    /// It keeps what was changed.
    Stored,
    /// It is the form of what the model keeps.
    Structure,
    /// It reads what the model reads.
    Reference,
    /// It changes without asking for what the model asks for.
    Unguarded,
}

/// A text of the specification that is once in a definition, or once in
/// all of the file.
#[derive(Clone, Debug, PartialEq, Eq, Deserialize, Serialize)]
#[serde(untagged)]
pub(crate) enum Spot {
    Text(String),
    In(In),
}

#[derive(Clone, Debug, PartialEq, Eq, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct In {
    #[serde(rename = "in")]
    pub within: String,
    pub has: String,
}

/// A text of a file of the code. Which line it is on is looked up, so
/// that it is followed as the file changes.
#[derive(Clone, Debug, PartialEq, Eq, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct Place {
    /// A file, with the lines to look in first, if the text is in it
    /// more than once: `src/rules.ts`, or `src/rules.ts:22-26`.
    pub code: String,
    #[serde(default)]
    pub has: Option<String>,
    /// It is a comment, which no run follows.
    #[serde(default)]
    pub comment: bool,
    /// How the line begins that ends what the text begins.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub until: Option<String>,
}

/// Where the code keeps something.
#[derive(Clone, Debug, PartialEq, Eq, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct Store {
    pub id: String,
    pub says: String,
    #[serde(default)]
    pub code: Vec<Place>,
}

/// What the code does to an object, which the model has no action for.
#[derive(Clone, Debug, PartialEq, Eq, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct Outside {
    pub id: String,
    pub object: String,
    pub kind: Beside,
    pub says: String,
    /// What a page calls it.
    #[serde(default)]
    pub role: Option<String>,
    /// The action of the model it is most like.
    #[serde(default)]
    pub like: Option<String>,
    #[serde(default)]
    pub note: Option<String>,
    #[serde(default)]
    pub gap_id: Option<String>,
    #[serde(default)]
    pub code: Vec<Place>,
}

/// How the code comes to an object beside the model's actions.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Beside {
    /// Another way into an operation that the model has.
    Entry,
    /// An operation that the model has none of.
    Outside,
}

/// What is not known of a property.
#[derive(Clone, Debug, PartialEq, Eq, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct Unverified {
    /// The invariant of the contract, by its id.
    pub property: String,
    pub says: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub note: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub gap_id: Option<String>,
}

/// What an operation asks for, beside what a property reads.
#[derive(Clone, Debug, PartialEq, Eq, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct Contrast {
    pub property: String,
    pub object: String,
    pub guard: Side,
    pub read: Side,
    /// The two look at the same.
    #[serde(default)]
    pub same: bool,
    #[serde(default)]
    pub says: Option<String>,
    #[serde(default)]
    pub gap_id: Option<String>,
}

/// A text of a definition of the model, and what it means.
#[derive(Clone, Debug, PartialEq, Eq, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct Side {
    #[serde(rename = "in")]
    pub within: String,
    pub has: String,
    #[serde(default)]
    pub says: Option<String>,
}

/// What a test sees of the model.
#[derive(Clone, Debug, PartialEq, Eq, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct Observed {
    pub id: String,
    /// The expression of the specification that it is.
    pub quint: String,
    /// Where a test reads it.
    pub by: String,
    #[serde(default)]
    pub says: Option<String>,
}

impl Place {
    /// The file, and the lines to look in, from 1.
    pub fn parts(&self) -> (&str, Option<(usize, usize)>) {
        let lines = |lines: &str| {
            let (from, to) = lines.split_once('-').unwrap_or((lines, lines));
            let lines: (usize, usize) = (from.parse().ok()?, to.parse().ok()?);
            (lines.0 > 0 && lines.0 <= lines.1).then_some(lines)
        };
        let split = self.code.rsplit_once(':');
        match split.and_then(|(file, said)| Some((file, lines(said)?))) {
            Some((file, lines)) => (file, Some(lines)),
            None => (&self.code, None),
        }
    }
}

impl Said {
    /// The modules that are run: the main one, then each scene once.
    pub fn modules(&self) -> Vec<Module<'_>> {
        let mut all = vec![Module {
            name: &self.main,
            scene: None,
        }];
        for scene in &self.scenes {
            if all.iter().all(|one| one.name != scene.module) {
                all.push(Module {
                    name: &scene.module,
                    scene: Some(scene),
                });
            }
        }
        all
    }

    /// The `val`s to reach where the property `id` holds.
    pub fn reaches_of(&self, id: &str) -> &[Reach] {
        self.reaches.get(id).map_or(&[], Vec::as_slice)
    }

    pub fn all(&self) -> impl Iterator<Item = &Pair> {
        self.pairs.iter().chain(&self.assumptions)
    }

    /// Every file of the code it names.
    pub fn files(&self) -> BTreeSet<&str> {
        let links = self.all().flat_map(|pair| &pair.links);
        let places = links.flat_map(|link| &link.code);
        let stores = self.stores.iter().flat_map(|store| &store.code);
        let outside = self.outside.iter().flat_map(|outside| &outside.code);
        let places = places.chain(stores).chain(outside);
        places.map(|place| place.parts().0).collect()
    }

    /// What is wrong with it by itself, each with where it is; `invariants`
    /// are the contract's.
    pub fn problems(&self, invariants: &BTreeSet<&str>) -> Vec<String> {
        let mut problems = Vec::new();
        let plain = |file: &str| !file.contains(['/', '\\']) && !file.starts_with('.');
        let is_qnt = std::path::Path::new(&self.file)
            .extension()
            .is_some_and(|extension| extension == "qnt");
        if !is_qnt || !plain(&self.file) {
            problems.push(format!(
                "model.file is `{}`: name a `.qnt` file of the contract's own folder",
                self.file
            ));
        }
        let name = |name: &str| {
            name.starts_with(|c: char| c.is_ascii_alphabetic() || c == '_')
                && name.chars().all(|c| c.is_ascii_alphanumeric() || c == '_')
        };
        if !name(&self.main) {
            problems.push(format!("model.main is `{}`: name a module", self.main));
        }
        for (nth, scene) in self.scenes.iter().enumerate() {
            if !name(&scene.module) {
                problems.push(format!(
                    "model.scenes[{nth}].module is `{}`: name a module",
                    scene.module
                ));
            }
        }
        for (id, val) in &self.properties {
            if !invariants.contains(id.as_str()) {
                problems.push(format!(
                    "model.properties names `{id}`, which is no invariant of the contract"
                ));
            }
            if !name(val) {
                problems.push(format!("model.properties.{id} is `{val}`: name a `val`"));
            }
        }
        for (id, reaches) in &self.reaches {
            for reach in reaches {
                let val = reach.val();
                if !name(val) {
                    problems.push(format!("model.reaches.{id} has `{val}`: name a `val`"));
                }
                if let Some(scene) = reach.scene().filter(|scene| !name(scene)) {
                    problems.push(format!(
                        "model.reaches.{id} has `{val}` in the scene `{scene}`: name a module"
                    ));
                }
            }
        }
        let mut ids = BTreeSet::new();
        let lists = [("pairs", &self.pairs), ("assumptions", &self.assumptions)];
        for (list, pairs) in lists {
            for (nth, pair) in pairs.iter().enumerate() {
                let place = format!("model.{list}[{nth}] ({})", pair.id);
                if !ids.insert(&pair.id) {
                    problems.push(format!("{place}: another has the id `{}` too", pair.id));
                }
                if pair.symbols.is_empty() {
                    problems.push(format!(
                        "{place}: symbols is empty: name the definitions it is of"
                    ));
                }
                if list == "pairs" && pair.state.is_some() {
                    problems.push(format!(
                        "{place}: state is of an assumption: leave it out, or write it in \
                         `assumptions`"
                    ));
                }
                for (nth, link) in pair.links.iter().enumerate() {
                    problems.extend(
                        link.problem()
                            .map(|why| format!("{place}.links[{nth}]: {why}")),
                    );
                }
            }
        }
        let stores = self.stores.iter().map(|store| (&store.id, &store.code));
        let outside = self
            .outside
            .iter()
            .map(|outside| (&outside.id, &outside.code));
        for (list, all) in [
            ("stores", stores.collect::<Vec<_>>()),
            ("outside", outside.collect()),
        ] {
            let mut ids = BTreeSet::new();
            for (nth, (id, code)) in all.into_iter().enumerate() {
                let place = format!("model.{list}[{nth}] ({id})");
                if !ids.insert(id) {
                    problems.push(format!("{place}: another has the id `{id}` too"));
                }
                problems.extend(wrong(code).map(|why| format!("{place}: {why}")));
            }
        }
        problems.extend(self.structure_problems());
        problems
    }

    /// What is wrong with the actors, the boundaries and what is said of
    /// the actions, by themselves.
    fn structure_problems(&self) -> Vec<String> {
        let mut problems = Vec::new();
        let mut ids = BTreeSet::new();
        for (nth, actor) in self.actors.iter().enumerate() {
            if !ids.insert(actor.id.as_str()) {
                problems.push(format!(
                    "model.actors[{nth}] ({}): another has the id `{}` too",
                    actor.id, actor.id
                ));
            }
        }
        let actor = |id: &str| self.actors.iter().find(|actor| actor.id == id);
        let mut boundaries = BTreeSet::new();
        for (nth, boundary) in self.boundaries.iter().enumerate() {
            let place = format!("model.boundaries[{nth}] ({})", boundary.id);
            if !boundaries.insert(boundary.id.as_str()) {
                problems.push(format!("{place}: another has the id `{}` too", boundary.id));
            }
            for (end, id) in [("from", &boundary.from), ("to", &boundary.to)] {
                match actor(id) {
                    None => problems.push(format!(
                        "{place}: {end} is `{id}`, which is none of model.actors"
                    )),
                    Some(actor) if actor.role == Stands::Person => problems.push(format!(
                        "{place}: {end} is `{id}`, a person: a boundary is between systems and \
                         devices, and a person is fingers and eyes"
                    )),
                    Some(_) => {}
                }
            }
            let mut faults = BTreeSet::new();
            for fault in &boundary.faults {
                if !faults.insert(fault.id.as_str()) {
                    problems.push(format!("{place}: two faults have the id `{}`", fault.id));
                }
            }
        }
        for (action, said) in &self.actions {
            for (end, id) in [("from", &said.from), ("to", &said.to)] {
                if let Some(id) = id.as_ref().filter(|id| actor(id).is_none()) {
                    problems.push(format!(
                        "model.actions.{action}: {end} is `{id}`, which is none of model.actors"
                    ));
                }
            }
        }
        problems
    }
}

/// A module that is run: the main one, which is no scene, or a scene.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Module<'s> {
    pub name: &'s str,
    pub scene: Option<&'s Scene>,
}

impl Module<'_> {
    /// As a line of what was found names it: the main one by nothing.
    pub fn kept(&self) -> Option<&str> {
        self.scene.map(|scene| scene.module.as_str())
    }
}

/// What is wrong with one of the places `code`.
fn wrong(code: &[Place]) -> Option<String> {
    code.iter().find_map(|place| {
        let (file, lines) = place.parts();
        if let Some(why) = path_wrong(file) {
            return Some(format!("code: `{file}` {why}"));
        }
        if place.until.is_some() && place.has.is_none() {
            return Some(format!(
                "code: `until` ends what a text of `{file}` begins: say that text in `has`"
            ));
        }
        (lines.is_none() && place.has.is_none())
            .then(|| format!("code: say a text of `{file}` in `has`, or lines, as `{file}:22-26`"))
    })
}

impl Link {
    fn problem(&self) -> Option<String> {
        if self.gap && !self.code.is_empty() {
            return Some(
                "`gap` says that the code has nothing for it, and `code` names some".into(),
            );
        }
        wrong(&self.code)
    }
}
