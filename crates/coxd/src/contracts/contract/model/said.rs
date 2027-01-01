//! What a contract says of its Quint model: which definitions stand for
//! which lines of the code, what the model takes for granted, and how a
//! test sees what it speaks of. A contract with a specification of its
//! own writes it as `model`; one of a pattern alone has it made of its
//! switches, in the same form, so that a page is told both alike.

use std::collections::{BTreeMap, BTreeSet};

use serde::{Deserialize, Serialize};

use std::path::Path;

use super::super::grounds;
use super::super::table::path_wrong;
use crate::contracts::refs::Ref;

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
    /// Files of actors, boundaries and actions that several contracts
    /// have in common, each a JSON file by its path from the contract's
    /// folder, as `../shared/printers.json`. What the contract says
    /// itself of an actor, a boundary or an action stands in place of
    /// what such a file says of it.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub shared: Vec<String>,
}

/// What a file of `shared` says.
#[derive(Clone, Debug, Default, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct Shared {
    #[serde(default)]
    pub actors: Vec<Actor>,
    #[serde(default)]
    pub boundaries: Vec<Boundary>,
    #[serde(default)]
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
    pub states: Vec<StateDecl>,
    /// What is seen of it from outside, which a property is said by.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub observes: Vec<Observes>,
    /// How it breaks by itself, as by stopping and starting again.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub faults: Vec<Fault>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub note: Option<String>,
}

/// A variable that is a state of an actor or of a boundary: its name
/// alone, or with what a page says of it.
#[derive(Clone, Debug, PartialEq, Eq, Deserialize, Serialize)]
#[serde(untagged)]
pub enum StateDecl {
    Var(String),
    Whole(StateSaid),
}

#[derive(Clone, Debug, PartialEq, Eq, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct StateSaid {
    pub var: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub kind: Option<Kept>,
    /// What a page marks it with, in place of what `kind` is called.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub badge: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub says: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub note: Option<String>,
}

/// What a state is to the one that keeps it.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Kept {
    /// It outlives a restart.
    Persist,
    /// A restart loses it.
    Volatile,
    /// It is set, not come to.
    Config,
    /// It is seen from outside.
    Observed,
    /// On its way over a boundary, there and back.
    Outbound,
    Inbound,
}

impl StateDecl {
    /// The variable, as the specification names it: `Oes::slips`.
    pub fn var(&self) -> &str {
        match self {
            Self::Var(var) => var,
            Self::Whole(said) => &said.var,
        }
    }

    pub fn said(&self) -> Option<&StateSaid> {
        match self {
            Self::Var(_) => None,
            Self::Whole(said) => Some(said),
        }
    }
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
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub protocol: Option<String>,
    /// The module of the specification that is it, where what is on its
    /// way is kept apart from the two it is between.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub module: Option<String>,
    /// The variables that are what is on its way.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub states: Vec<StateDecl>,
    /// What of the code each of `direction`, `sync` and `irreversible`
    /// is said from.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub evidence: Option<Evidence>,
    #[serde(default)]
    pub faults: Vec<Fault>,
}

/// What the profile of a boundary is said from, axis by axis.
#[derive(Clone, Debug, Default, PartialEq, Eq, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct Evidence {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub direction: Option<Basis>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub sync: Option<Basis>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub irreversible: Option<Basis>,
}

/// Why the model says something as it does: how it says it, what of the
/// real thing that is, and where the code shows it.
#[derive(Clone, Debug, Default, PartialEq, Eq, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct Basis {
    #[serde(default, rename = "abstract", skip_serializing_if = "Option::is_none")]
    pub model: Option<String>,
    #[serde(default, rename = "basis", skip_serializing_if = "Option::is_none")]
    pub real: Option<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub refs: Vec<String>,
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

/// A way a boundary, or an actor, breaks.
#[derive(Clone, Debug, PartialEq, Eq, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct Fault {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub id: Option<String>,
    pub name: String,
    pub status: Injected,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub detail: Option<String>,
    /// What of the real thing makes it happen.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub basis: Option<String>,
    /// Where the code shows that.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub refs: Vec<String>,
    /// The actions of the specification a step of which is it.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub actions: Vec<String>,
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
    /// It answers what was asked before.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub reply: bool,
    /// What it sends never arrives.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub lost: bool,
    /// The fault it is, by its id, or else its name.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub fault: Option<String>,
    /// The boundary it crosses, by id.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub boundary: Option<String>,
    /// The functions of the code it enters, in the order they run: where
    /// one hands over by a channel or a wire, what takes it is the next.
    /// An empty one says that no code runs at it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(crate) code: Option<Vec<Place>>,
    /// How it goes on in the same step of the model, in order: the first
    /// from `to`, each other from where the one before it ends.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub then: Vec<Leg>,
}

impl Move {
    pub(crate) fn places(&self) -> &[Place] {
        self.code.as_deref().unwrap_or_default()
    }

    /// What is wrong with how it goes on, each after the key it is of:
    /// an end that is no `actor`, or a crossing that is no `boundary`.
    fn legs_problems(
        &self,
        actor: impl Fn(&str) -> bool,
        boundary: impl Fn(&str) -> bool,
    ) -> Vec<String> {
        let mut problems = Vec::new();
        if self.to.is_none() && !self.then.is_empty() {
            problems.push("then: it goes on from `to`, which is not said: name it".to_owned());
        }
        let mut at = self.to.as_deref();
        for (nth, leg) in self.then.iter().enumerate() {
            let to = leg.to.as_str();
            if !actor(to) {
                problems.push(format!(
                    "then[{nth}]: to is `{to}`, which is none of model.actors"
                ));
            } else if at == Some(to) {
                problems.push(format!(
                    "then[{nth}]: to is `{to}`, where it starts: name the actor it goes on to"
                ));
            }
            if let Some(id) = leg.boundary.as_deref().filter(|id| !boundary(id)) {
                problems.push(format!(
                    "then[{nth}]: boundary is `{id}`, which is none of model.boundaries"
                ));
            }
            at = Some(to);
        }
        problems
    }
}

/// How an action goes on, in the same step of the model, from the actor
/// where what is before it ends.
#[derive(Clone, Debug, PartialEq, Eq, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct Leg {
    /// The actor it goes to, by id.
    pub to: String,
    /// What the page calls it.
    pub label: String,
    /// As of a [`Move`].
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub reply: bool,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub lost: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub boundary: Option<String>,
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

impl Fault {
    /// What it is known by: its id, or else its name.
    pub fn key(&self) -> &str {
        self.id.as_deref().unwrap_or(&self.name)
    }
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
    /// The module that each actor and each boundary is said to be.
    pub fn part_modules(&self) -> impl Iterator<Item = &str> {
        let actors = self.actors.iter().map(|actor| &actor.module);
        let boundaries = self.boundaries.iter().map(|boundary| &boundary.module);
        (actors.chain(boundaries)).filter_map(|module| module.as_deref())
    }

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
        let moves = self.actions.values().flat_map(Move::places);
        let places = places.chain(stores).chain(outside).chain(moves);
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
        problems.extend(self.parts_problems());
        problems
    }

    /// What is wrong with the files in common it names, and with its
    /// actors and boundaries where it names none: with some, an actor
    /// may be said in one of them, and what is wrong is told once they
    /// are read.
    fn parts_problems(&self) -> Vec<String> {
        if self.shared.is_empty() {
            return self.structure_problems();
        }
        let wrong = self.shared.iter().enumerate().filter(|(_, file)| {
            let json = Path::new(file)
                .extension()
                .is_some_and(|extension| extension == "json");
            !json || file.starts_with('/')
        });
        wrong
            .map(|(nth, file)| {
                format!(
                    "model.shared[{nth}] is `{file}`: name a `.json` file by its path from the \
                     contract's folder"
                )
            })
            .collect()
    }

    /// It with what its files in common say, of the contract's folder
    /// `home` in the project `root`, and why each that does not read
    /// does not. What it says itself of an actor, a boundary or an
    /// action stands in place of what a file says of it, and a later
    /// file's in place of an earlier one's.
    pub fn joined(&self, home: &Path, root: &Path) -> (Self, Vec<String>) {
        let mut problems = Vec::new();
        let files = self.shared.iter().map(|file| {
            let read = grounds::text(&home.join(file), root).map_err(|why| why.says(file));
            let said = read.and_then(|(_, text)| {
                serde_json::from_str::<Shared>(&text)
                    .map_err(|error| format!("{file} does not read: {error}"))
            });
            said.unwrap_or_else(|why| {
                problems.push(why);
                Shared::default()
            })
        });
        // The contract's own come first, in its order, and a later file
        // says what an earlier one said in its place.
        let files: Vec<Shared> = files.collect();
        let mut all = Shared {
            actors: self.actors.clone(),
            boundaries: self.boundaries.clone(),
            actions: BTreeMap::new(),
        };
        let own = (self.actors.len(), self.boundaries.len());
        for said in files {
            for actor in said.actors {
                match all.actors.iter().position(|one| one.id == actor.id) {
                    Some(at) if at < own.0 => {}
                    Some(at) => all.actors[at] = actor,
                    None => all.actors.push(actor),
                }
            }
            for boundary in said.boundaries {
                match all.boundaries.iter().position(|one| one.id == boundary.id) {
                    Some(at) if at < own.1 => {}
                    Some(at) => all.boundaries[at] = boundary,
                    None => all.boundaries.push(boundary),
                }
            }
            all.actions.extend(said.actions);
        }
        all.actions.extend(self.actions.clone());
        let joined = Self {
            actors: all.actors,
            boundaries: all.boundaries,
            actions: all.actions,
            shared: Vec::new(),
            ..self.clone()
        };
        if !self.shared.is_empty() {
            let wrong = joined.structure_problems().into_iter();
            problems.extend(wrong);
        }
        (joined, problems)
    }

    /// The texts of its files in common, each after its name, or why it
    /// does not read: what the model is told anew by.
    pub fn shared_texts(&self, home: &Path, root: &Path) -> Vec<String> {
        let texts = self.shared.iter().flat_map(|file| {
            let text = match grounds::text(&home.join(file), root) {
                Ok((_, text)) => text,
                Err(why) => why.says(file),
            };
            [file.clone(), text]
        });
        texts.collect()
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
            for id in boundary
                .faults
                .iter()
                .filter_map(|fault| fault.id.as_deref())
            {
                if !faults.insert(id) {
                    problems.push(format!("{place}: two faults have the id `{id}`"));
                }
            }
        }
        for (action, said) in &self.actions {
            problems
                .extend(wrong(said.places()).map(|why| format!("model.actions.{action}: {why}")));
            let crossed = said.boundary.as_ref();
            if let Some(id) = crossed.filter(|id| !boundaries.contains(id.as_str())) {
                problems.push(format!(
                    "model.actions.{action}: boundary is `{id}`, which is none of \
                     model.boundaries"
                ));
            }
            for (end, id) in [("from", &said.from), ("to", &said.to)] {
                if let Some(id) = id.as_ref().filter(|id| actor(id).is_none()) {
                    problems.push(format!(
                        "model.actions.{action}: {end} is `{id}`, which is none of model.actors"
                    ));
                }
            }
            let legs = said.legs_problems(|id| actor(id).is_some(), |id| boundaries.contains(id));
            problems.extend(
                legs.into_iter()
                    .map(|why| format!("model.actions.{action}.{why}")),
            );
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
