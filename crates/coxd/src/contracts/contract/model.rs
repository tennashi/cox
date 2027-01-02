//! The Quint model of a contract beside the code it speaks of, as a page
//! shows the two against each other: each property by its `val`, each
//! definition by the lines it stands for, and what is taken for granted.
//! A specification of the contract's own ([`said`]) and the one every
//! contract of a pattern is an instance of come to the same form here.
//!
//! The contract names texts, and never a line of a page's: where each is
//! now is looked up here ([`quint`] in the specification, [`grounds`] in
//! the checkout), and a text that is not there any more is a problem that
//! [`super::attention`] tells too, and that refuses a check of the
//! contract ([`Model::unpaired`]).

mod acts;
mod cards;
mod files;
mod objects;
mod quint;
mod said;
mod switches;
mod syntax;
mod takes;
mod typed;
mod vals;
mod words;

use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};

use cox_editor::language::Language;
use serde::Serialize;
use sha2::{Digest as _, Sha256};

use self::acts::Action;
pub(crate) use self::files::Files;
use self::objects::{Defined, Derived, Object};
pub(crate) use self::quint::Spec;
use self::quint::{Def, File, Kind, Piece, Token};
pub(crate) use self::said::In;
pub use self::said::{Actor, Boundary, Checker, Move};
use self::said::{Beside, Role, Side as SideSaid, Spot, Unverified};
pub(crate) use self::said::{
    Link as LinkSaid, Module, Named, Observed, Pair as PairSaid, Place, Reach as ReachSaid, Said,
    Taken,
};
pub use self::switches::Switched;
pub(crate) use self::switches::{
    Cell as SwitchCell, Off as SwitchOff, PlainFlag, Switch as ModelSwitch,
    judged as switch_judged, plain_flags_of, switches_of,
};
use self::switches::{Cell, Switch};
pub(crate) use self::takes::{INIT, STEP, TAKEN, Takes, takes_of};
use self::typed::{Declared as TypeDeclared, Typed};
pub(crate) use self::vals::Ending;
use self::vals::Vals;
pub use self::vals::{Arrived, Found, Is, Take};
pub(crate) use self::vals::{
    FILE as VALS, RUN as VAL_RUN, Ran, Seeks, file_of as vals_of, is_run as is_val_run,
    runs_of as val_runs_of, written as vals_written,
};
pub(crate) use self::words::Words;
use super::fresh::{Measured, Watch};
use super::grounds::{self, Places, Watched};
use crate::contracts::pattern::{Standing, Status, Step};
use crate::contracts::refs::{Atlas, Ref};
use crate::reading::colors;

pub(crate) use self::said::Spot as SpotSaid;
pub(crate) use self::said::{
    Basis, Direction, Evidence, Fault, Kept, Observes, ReachIn, Role as LinkRole, Stands,
    StateDecl, Sync, Unverified as UnverifiedSaid,
};

/// How many lines of the code are shown above and below one that is
/// named.
const AROUND: usize = 3;

/// How many lines after a text the line that ends what it begins is
/// looked for.
const FAR: usize = 40;

/// A specification and its pairs, whoever wrote them.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Declared {
    pub said: Said,
    /// The files of the specification, each its name and its text, when
    /// they are the pattern's own and no file of the contract.
    pub library: Vec<(String, String)>,
    /// What whoever declared it found wrong with it, told with what is
    /// wrong with the specification: of one an AEL repository declares,
    /// what `.ael/` says of it that does not hold.
    pub told: Vec<String>,
    /// What the Map calls its parts, of one whose specification is to call
    /// their modules so.
    pub words: Option<Words>,
}

/// The model as the page is told it.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Model {
    pub kind: Whose,
    pub name: String,
    pub main: String,
    /// The pattern whose tests and checks the contract has.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub pattern: Option<&'static str>,
    /// The folder each of the files is named from, where they are files
    /// of the project's.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub folder: Option<PathBuf>,
    pub files: Vec<File>,
    pub properties: Vec<Property>,
    pub pairs: Vec<Pair>,
    pub assumptions: Vec<Pair>,
    pub observed: Vec<Seen>,
    /// The lines of the code the pairs name, and some around them.
    pub sources: Vec<Source>,
    /// What of the specification is not as the contract says.
    pub problems: Vec<String>,
    /// The types of the specification.
    pub types: Vec<TypeDeclared>,
    /// What the specification keeps, each with the operations on it.
    pub objects: Vec<Object>,
    /// The operations, each once.
    pub actions: Vec<Action>,
    /// The definitions that are no action and no type.
    pub defs: Vec<Defined>,
    /// Where the code keeps what the specification has as its variables.
    pub stores: Vec<Store>,
    /// What the code does to an object beside the operations.
    pub outside: Vec<Outside>,
    /// What is not known of a property.
    pub unverified: Vec<Unverified>,
    /// Where an operation and a property look at an object differently.
    pub contrasts: Vec<Contrast>,
    /// The switches of a specification of the contract's own, each with
    /// what turning it off alone came to.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub switches: Vec<OfSwitch<Broke>>,
    /// What looks for a run that breaks a property, when that is a
    /// search of every state and not the simulator.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub checker: Option<Checker>,
    /// Each action a module of the contract's own specification chooses
    /// among as it steps, with whether a run takes it, of the main module
    /// or else of a scene.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub takes: Vec<Take>,
    /// The boxes the model is of.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub actors: Vec<Actor>,
    /// Where two of them talk, and how that is broken on purpose.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub boundaries: Vec<Boundary>,
    /// What the contract says of an action of a run, by its name, for a
    /// page that draws the run between the actors.
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    pub lanes: BTreeMap<String, Lane>,
    /// What the specification says of each state of an actor or a
    /// boundary, and of the actions that change it.
    #[serde(flatten)]
    pub cards: cards::Cards,
}

/// What a property speaks of.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Speaks {
    /// Every state: that something never is.
    #[default]
    Safety,
    /// A whole run: that something comes to be.
    Liveness,
}

impl Speaks {
    #[expect(
        clippy::trivially_copy_pass_by_ref,
        reason = "serde asks it of a reference"
    )]
    fn is_safety(&self) -> bool {
        *self == Self::Safety
    }
}

/// What looks for the runs of the specification of `files` that `said`
/// is of: the one it names, and a search of every state where it names
/// none and a property is a `temporal`.
pub(crate) fn checker_of(said: &Said, files: &[(String, String)]) -> Checker {
    said.checker.unwrap_or_else(|| {
        if temporal_of(said, files).is_empty() {
            Checker::Sim
        } else {
            Checker::Tlc
        }
    })
}

/// What is seen of the actors of `said` that is computed in a run of the
/// specification of `files` and is no variable, each as such a run names
/// it: a search of every state tells its value in each state too.
pub(crate) fn computed_of(said: &Said, files: &[(String, String)]) -> Vec<String> {
    let spec = Spec::read(files, Some(&said.main));
    let scope = cards::Scope::of(&spec).keeping(said.part_modules());
    let seen = said.actors.iter().flat_map(|actor| &actor.observes);
    scope.computed(&said.main, seen.filter_map(|seen| seen.variable.as_deref()))
}

/// [`words::settled`], of the specification of `files`.
pub(crate) fn settled(said: &Said, files: &[(String, String)]) -> Said {
    words::settled(said, &Spec::read(files, Some(&said.main)))
}

/// The `val`s of the properties of `said` that are a `temporal` of the
/// specification of `files`.
pub(crate) fn temporal_of<'s>(said: &'s Said, files: &[(String, String)]) -> BTreeSet<&'s str> {
    let spec = Spec::read(files, Some(&said.main));
    let vals = said.properties.values().map(String::as_str);
    vals.filter(|val| spec.is_temporal(val)).collect()
}

/// A switch, and the runs that break something with it off alone.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct OfSwitch<B> {
    pub name: String,
    pub is: Switched,
    pub breaks: Vec<B>,
}

/// A property that breaks in a module with a switch off.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct Broke {
    pub property: String,
    pub val: String,
    pub module: String,
    /// The run that breaks it, its first state too.
    pub steps: Vec<Step>,
}

/// A module in which a property breaks with a switch off.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct BrokeIn {
    pub module: String,
    /// What happens in it, or its module's name.
    pub says: String,
    pub steps: Vec<Step>,
}

/// What the contract says of an action of a run (see [`Move`]), with
/// where the code it enters is now in place of how it says it: none of
/// it, where it says some and none is there any more.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct Lane {
    #[serde(flatten)]
    pub said: Move,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub code: Option<Vec<Token>>,
}

/// Where the code keeps something.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct Store {
    pub id: String,
    pub says: String,
    pub code: Vec<Token>,
}

/// What the code does to an object, which the specification has no
/// action for.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct Outside {
    pub id: String,
    pub object: String,
    pub kind: Beside,
    pub says: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub role: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub like: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub note: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub gap_id: Option<String>,
    pub code: Vec<Token>,
}

/// What an operation asks for, beside what a property reads.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct Contrast {
    pub property: String,
    pub object: String,
    pub guard: Side,
    pub read: Side,
    pub same: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub says: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub gap_id: Option<String>,
}

/// A text of a definition, where it is and in pieces.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct Side {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub at: Option<Token>,
    pub expr: Vec<Piece>,
    #[serde(rename = "in")]
    pub within: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub says: Option<String>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Whose {
    /// The contract's own.
    Domain,
    /// The pattern's.
    Library,
}

/// A property by its `val`.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct Property {
    pub id: String,
    /// As the contract says it.
    pub says: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub val: Option<String>,
    /// Whether it is of every state, or of a whole run.
    #[serde(skip_serializing_if = "Speaks::is_safety")]
    pub kind: Speaks,
    /// Where the `val` is.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub at: Option<Token>,
    /// What it says, in pieces.
    pub expr: Vec<Piece>,
    /// How the code stands, and the model where no run of the code tells.
    pub status: Status,
    pub found: Found,
    /// What was found of it in each scene the contract lists, beside
    /// `found`, which is of the main module.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub scenes: Vec<InScene>,
    /// The fields it reads, through the definitions it uses.
    pub reads: Vec<String>,
    /// The objects it reads.
    pub objects: Vec<String>,
    /// The definitions it uses.
    pub defs: Vec<String>,
    /// The actors and the boundaries it reads, by id.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub reads_parts: Vec<String>,
    /// What it is made of, of a model that says its parts: what is
    /// promised, what that is said of, and what is taken to go on
    /// happening.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub terms: Vec<cards::PropertyTerm>,
    /// What each promise among them is given for each name it is said
    /// of.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub bindings: Vec<cards::PropertyBinding>,
    /// The operations that create or remove one of its objects, or give
    /// a field it reads.
    pub operations: Vec<String>,
    /// The switches that it breaks without, and those that an operation
    /// of it has and that no property breaks without.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub switches: Vec<OfSwitch<BrokeIn>>,
    /// Whether it holds in a module that it was not tried in with a
    /// switch of that module off.
    #[serde(skip)]
    pub(crate) switch_not_run: bool,
}

/// What was found of a property in one scene.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct InScene {
    pub module: String,
    /// What happens in it, or its module's name.
    pub says: String,
    pub found: Found,
}

impl Property {
    /// What was found of it in each module that is run, the main one
    /// first, which is `main`.
    pub(crate) fn found_in<'p>(
        &'p self,
        main: &'p str,
    ) -> impl Iterator<Item = (&'p str, &'p Found)> {
        let scenes = self.scenes.iter();
        let scenes = scenes.map(|scene| (scene.module.as_str(), &scene.found));
        std::iter::once((main, &self.found)).chain(scenes)
    }

    /// The states it speaks of that no run came to in any module one
    /// was looked for in, by their `val`s: there, nothing tells that it
    /// holds of more than nothing.
    pub(crate) fn never_reaches(&self) -> Vec<&str> {
        let reaches = || self.found_in("").flat_map(|(_, found)| &found.reaches);
        let mut never: Vec<&str> = Vec::new();
        for reach in reaches() {
            let val = reach.val.as_str();
            let mut of = reaches().filter(|one| one.val == val);
            if !never.contains(&val) && of.all(|one| one.is == Arrived::Unreached) {
                never.push(val);
            }
        }
        never
    }

    /// Whether the state `val` was looked for only where it breaks, as
    /// one listed for such a scene is.
    pub(crate) fn sought_where_it_breaks(&self, val: &str) -> bool {
        let found = self.found_in("").map(|(_, found)| found);
        let mut sought = found.filter(|found| found.reaches.iter().any(|one| one.val == val));
        sought.all(|found| found.is == Is::Breaks)
    }

    /// Whether a state it speaks of was not looked for in a module it
    /// is to be reached in, or it was not tried in one it holds in with
    /// a switch off.
    pub(crate) fn part_not_run(&self) -> bool {
        let mut reaches = self.found_in("").flat_map(|(_, found)| &found.reaches);
        reaches.any(|reach| reach.is == Arrived::NotRun) || self.switch_not_run
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct Pair {
    pub id: String,
    pub group: Group,
    pub symbols: Vec<String>,
    /// What the page calls it: its one symbol as the specification says
    /// it, or the names of several.
    pub quint: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub value: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub code: Option<Named>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub says: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub why: Option<String>,
    pub map: Vec<OnMap>,
    pub links: Vec<Link>,
    pub state: State,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub test: Option<String>,
    pub switches: Vec<String>,
    pub scenarios: Vec<String>,
    pub affects: Vec<Affects>,
    /// What a page calls its operations.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub role: Option<String>,
    /// The object its operations are of first.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub object: Option<String>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Group {
    State,
    Rule,
    Assumption,
}

/// Whether a change of what a pair rests on is seen.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(untagged)]
pub enum State {
    Code(Watched),
    Taken(Taken),
}

/// A property a pair has a say in.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct Affects {
    pub property: String,
    /// The `val` names it.
    pub direct: bool,
    /// What the `val` names that goes by it, when it does not.
    pub through: Vec<String>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct OnMap {
    pub kind: &'static str,
    pub id: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub to: Option<String>,
    pub name: String,
    pub missing: bool,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct Link {
    /// Its number among those of its pair, from 1.
    pub n: usize,
    pub says: String,
    pub quint: Vec<Token>,
    pub code: Vec<Token>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub note: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub tag: Option<String>,
    pub gap: bool,
    pub symbols: Vec<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub role: Option<Role>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub gap_id: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub store: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct Seen {
    pub id: String,
    pub quint: Vec<Piece>,
    pub symbols: Vec<String>,
    pub by: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub says: Option<String>,
}

/// A file of the code, by the lines of it that are shown.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct Source {
    /// As the contract writes it.
    pub file: String,
    /// From the project's folder, as the map names it.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub path: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub href: Option<String>,
    pub watch: Watched,
    pub lines: Vec<Line>,
    /// Why it does not say what the contract names in it.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub problem: Option<String>,
    /// The pairs that name it.
    #[serde(skip)]
    pub of: BTreeSet<String>,
    /// Those that name what it does not say.
    #[serde(skip)]
    pub lost: BTreeSet<String>,
    /// Each thing it does not say, with the pair that names it.
    #[serde(skip)]
    pub each: Vec<String>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct Line {
    pub n: usize,
    pub text: String,
    /// Its colors, by the syntax of all of its file.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub colors: Option<colors::Line>,
}

/// What a contract's own model names that is not there, or is there more
/// than once: each thing once, with the pair that names it. A check
/// refuses by it.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct Unpaired {
    /// The texts of the code.
    pub code: Vec<String>,
    /// What of the specification is not as the contract says.
    pub spec: Vec<String>,
    /// The nodes, states, places and lines of the Map.
    pub map: Vec<String>,
}

impl Unpaired {
    /// Takes in what is missing of `other` and not of this, each said
    /// after `of`.
    pub(crate) fn extend(&mut self, of: &str, other: Self) {
        for (all, more) in [
            (&mut self.code, other.code),
            (&mut self.spec, other.spec),
            (&mut self.map, other.map),
        ] {
            let more: Vec<String> = (more.iter().filter(|why| !all.contains(why)))
                .map(|why| format!("{of}{why}"))
                .collect();
            all.extend(more);
        }
    }
}

impl Model {
    /// What it names that is not there. A pattern's own model names
    /// nothing that the contract's author can put right, so it has none.
    pub(crate) fn unpaired(&self) -> Unpaired {
        if self.kind == Whose::Library {
            return Unpaired::default();
        }
        let pairs = self.pairs.iter().chain(&self.assumptions);
        let on_map = pairs.flat_map(|pair| {
            let missing = pair.map.iter().filter(|on_map| on_map.missing);
            missing.map(|on_map| on_map.lacking(&pair.id))
        });
        Unpaired {
            code: (self.sources.iter())
                .flat_map(|source| source.each.clone())
                .collect(),
            spec: self.problems.clone(),
            map: on_map.collect(),
        }
    }
}

impl OnMap {
    /// That the Map has none of it, which the pair `id` names.
    fn lacking(&self, id: &str) -> String {
        let kind = match self.kind {
            kind @ ("state" | "place" | "line") => kind,
            _ => "node",
        };
        let named = match &self.to {
            Some(to) => format!("`{}` → `{to}`", self.id),
            None => format!("`{}`", self.id),
        };
        format!("the Map has no {kind} {named}, for {id}")
    }
}

/// An invariant of a contract of no pattern, as a property is told of it.
pub(super) struct Claim<'g> {
    pub id: &'g str,
    pub says: &'g str,
    pub status: Status,
}

/// What a model is told from, beside what the contract says.
pub(super) struct Given<'g> {
    /// The contract's folder.
    pub home: &'g Path,
    pub places: Places<'g>,
    pub measured: &'g Measured,
    pub watch: &'g Watch,
    pub atlas: &'g Atlas,
    pub invariants: Vec<Claim<'g>>,
    /// How each property stands, of a contract of a pattern.
    pub standings: Option<&'g [Standing]>,
    /// What each property is called, where that is not what its
    /// invariant says.
    pub titles: &'g BTreeMap<String, String>,
    pub pattern: Option<&'static str>,
    /// The scenarios a switch of the pattern decides, if it has it.
    pub decided_by: &'g dyn Fn(&str) -> Option<Vec<String>>,
    /// Told for a list, which reads no code.
    pub alone: bool,
}

impl Declared {
    /// The files of the specification, with their names.
    fn files(&self, given: &Given<'_>) -> Result<Vec<(String, String)>, String> {
        if !self.library.is_empty() {
            return Ok(self.library.clone());
        }
        let files = Files::read(given.home, given.places.root, &self.said.file)?;
        Ok(files.all)
    }

    /// Makes `sum` another once a file of a specification of the
    /// contract's own in `home`, of the project in `root`, changes, or
    /// what is wrong with them does.
    pub(super) fn stamp(&self, sum: &mut Sha256, home: &Path, root: &Path) {
        if !self.library.is_empty() {
            return;
        }
        match Files::read(home, root, &self.said.file) {
            Ok(files) => {
                for part in files.all.iter().flat_map(|(name, text)| [name, text]) {
                    sum.update(part);
                    sum.update([0]);
                }
            }
            Err(why) => sum.update(why),
        }
        for part in self.said.shared_texts(home, root) {
            sum.update(part);
            sum.update([0]);
        }
    }

    /// The fields that the pairs name, as `Order.intent`.
    fn fields(&self) -> BTreeSet<&str> {
        (self.said.all())
            .flat_map(|pair| {
                let of_links = pair.links.iter().flat_map(|link| &link.symbols);
                pair.symbols.iter().chain(of_links)
            })
            .filter(|symbol| symbol.contains('.'))
            .map(String::as_str)
            .collect()
    }

    pub(super) fn told(&self, given: &Given<'_>) -> Model {
        if self.said.shared.is_empty() {
            return self.told_with(given, self.told.clone());
        }
        let (said, problems) = self.said.joined(given.home, given.places.root);
        let joined = Self {
            said,
            library: self.library.clone(),
            told: Vec::new(),
            words: self.words.clone(),
        };
        joined.told_with(given, [self.told.clone(), problems].concat())
    }

    /// [`Self::told`], of one whose files in common are read into it,
    /// with what was wrong with them.
    fn told_with(&self, given: &Given<'_>, mut problems: Vec<String>) -> Model {
        let files = self.files(given).unwrap_or_else(|why| {
            problems.push(why);
            Vec::new()
        });
        let spec = Spec::read(&files, Some(&self.said.main));
        let library = !self.library.is_empty();
        let settled = (self.words.is_some()).then(|| words::settled(&self.said, &spec));
        let said = settled.as_ref().unwrap_or(&self.said);
        let fields = self.fields();
        let typed = Typed::of(&spec);
        let mut derived = Derived::of(&typed, &fields);
        let mut telling = Telling {
            said,
            given,
            fields,
            spec: &spec,
            typed: &typed,
            derived: &derived,
            vals: if library {
                None
            } else {
                Some(Vals::read(given.home))
            },
            files: &files,
            sources: Sources::default(),
            problems,
        };
        if !spec.files.is_empty() && !library {
            telling.main();
            telling.scenes();
            telling.reaches();
            telling.structure();
            if let Some(words) = &self.words {
                telling.problems.extend(words.problems(said, &spec));
            }
        }
        let mut properties = telling.properties();
        let switches = telling.switches(&mut properties);
        let exprs = vals_behind(&properties, &spec);
        let mut pairs = |all: &[PairSaid], group: Option<Group>| -> Vec<Pair> {
            all.iter()
                .map(|one| telling.pair(one, group, &exprs))
                .collect()
        };
        let own = pairs(&said.pairs, None);
        let assumptions = pairs(&said.assumptions, Some(Group::Assumption));
        let observed = (said.observed.iter())
            .map(|one| telling.seen(one))
            .collect();
        let stores = telling.stores();
        let outside = telling.outside();
        let contrasts = telling.contrasts(&properties);
        telling.gaps(&properties);
        let lanes = telling.lanes();
        let takes = telling.takes();
        let Telling {
            sources, problems, ..
        } = telling;
        name(said, &mut derived);
        placed(said, &spec, &mut derived.actions);
        let (parted, cards) = parts(said, library, &typed, &mut properties);
        Model {
            kind: if library {
                Whose::Library
            } else {
                Whose::Domain
            },
            name: said.file.clone(),
            main: said.main.clone(),
            pattern: given.pattern,
            folder: (!library).then(|| given.home.to_owned()),
            properties,
            pairs: own,
            assumptions,
            observed,
            sources: sources.told(given),
            problems: [problems, cards.problems(&said.file)].concat(),
            types: derived.types,
            objects: derived.objects,
            actions: derived.actions,
            defs: derived.defs,
            stores,
            outside,
            unverified: said.unverified.clone(),
            contrasts,
            switches,
            checker: (!library && checker_of(said, &files) == Checker::Tlc).then_some(Checker::Tlc),
            takes,
            actors: parted.actors,
            boundaries: parted.boundaries,
            lanes,
            cards,
            files: shown(spec.files, given),
        }
    }
}

/// What each of `properties` names in its `val`, with what is behind each.
fn vals_behind<'p>(properties: &'p [Property], spec: &'p Spec) -> Vec<OfVal<'p>> {
    let of = |one: &'p Property| {
        let symbols = one.expr.iter().filter_map(|piece| piece.symbol.as_deref());
        let symbols: BTreeSet<&str> = symbols.collect();
        let behind = |symbol| spec.behind(defined(symbol));
        let all = symbols.into_iter().map(|one| (one, behind(one)));
        (one.id.as_str(), all.collect())
    };
    properties.iter().map(of).collect()
}

/// `files` of the specification as a page is told them: with their colors,
/// but for a list, which shows none of them.
fn shown(files: Vec<File>, given: &Given<'_>) -> Vec<File> {
    if given.alone {
        return files;
    }
    files.into_iter().map(File::colored).collect()
}

/// The model `said` as a page is told its parts, and what `typed` says
/// of them: each of `properties` is told the parts it
/// reads, and what is seen of an actor is named as a run says it,
/// whatever an import calls its module. One that says no part, or is a
/// library's, is told nothing more.
fn parts(
    said: &Said,
    library: bool,
    typed: &Typed<'_>,
    properties: &mut [Property],
) -> (Said, cards::Cards) {
    let mut said = said.clone();
    if library || said.actors.len() + said.boundaries.len() == 0 {
        return (said, cards::Cards::default());
    }
    let scope = cards::Scope::of(typed.spec).keeping(said.part_modules());
    let cards = scope.cards(&said, typed);
    for one in properties {
        let val = one.val.as_deref();
        one.reads_parts = val.map_or_default(|val| scope.reads_parts(&said, val));
        (one.terms, one.bindings) = val.map_or_default(|val| scope.property_made_of(&said, val));
    }
    let main = said.main.clone();
    for actor in &mut said.actors {
        let own = actor.module.clone();
        let seen = (actor.observes.iter_mut()).filter_map(|seen| seen.variable.as_mut());
        for var in seen {
            *var = scope
                .canonical(var, own.as_deref(), &main)
                .unwrap_or_else(|| var.clone());
        }
    }
    (said, cards)
}

/// Says of each of `actions` the module of `spec` it is written in, for
/// a model that says its actors, each of which may be a module.
fn placed(said: &Said, spec: &Spec, actions: &mut [Action]) {
    if said.actors.is_empty() {
        return;
    }
    for action in actions {
        let mut modules = spec.files[action.file].defs.iter();
        let around = modules
            .find(|def| def.kind == Kind::Module && def.from <= action.from && action.to <= def.to);
        action.module = around.map(|def| def.name.clone());
    }
}

/// Says of each object, operation and definition what the pairs of `said`
/// say of it.
fn name(said: &Said, derived: &mut Derived) {
    let pair_of = |symbol: &str| {
        let mut pairs = said.all();
        pairs.find(|pair| pair.symbols.iter().any(|one| one == symbol))
    };
    for action in &mut derived.actions {
        let entries = action.entries.iter().map(|entry| entry.name.as_str());
        let pair = pair_of(&action.name).or_else(|| entries.clone().find_map(pair_of));
        action.pair = pair.map(|pair| pair.id.clone());
    }
    for def in &mut derived.defs {
        def.pair = pair_of(&def.name).map(|pair| pair.id.clone());
    }
    // The object that a pair says its operations are of first, where
    // they are of it at all.
    let mut first: BTreeMap<String, String> = BTreeMap::new();
    for object in &derived.objects {
        for operation in &object.operations {
            let said = pair_of(&operation.action).and_then(|pair| pair.object.as_ref());
            if said == Some(&object.name) {
                first.insert(operation.action.clone(), object.name.clone());
            }
        }
    }
    for object in &mut derived.objects {
        let mut holders = object.held.iter().map(|held| held.name.as_str());
        let pair = pair_of(&object.name).or_else(|| holders.find_map(pair_of));
        if let Some(pair) = pair {
            object.pair = Some(pair.id.clone());
            object.says = pair.says.clone().or(object.says.take());
        }
        for operation in &mut object.operations {
            let pair = pair_of(&operation.action);
            operation.label = pair.and_then(|pair| pair.role.clone());
            if let Some(first) = first.get(&operation.action) {
                operation.primary = *first == object.name;
            }
        }
    }
}

/// A property, and what each symbol its `val` names goes by.
type OfVal<'v> = (&'v str, BTreeMap<&'v str, BTreeSet<&'v str>>);

/// The definition that has `symbol`, which may be a field of it.
fn defined(symbol: &str) -> &str {
    symbol.split('.').next().unwrap_or(symbol)
}

/// Where `has` is in the lines `within` of `text`, the file at `place`,
/// if it is there once.
fn token(place: usize, text: &File, within: (usize, usize), has: &str) -> Result<Token, usize> {
    let (from, to) = within;
    let lines = &text.lines[from - 1..to.min(text.lines.len())];
    match found(lines, None, Some(has)) {
        Ok((n, begins, ends)) => {
            let line = &lines[n - 1];
            Ok(Token::in_line(place, from + n - 1, line, begins, ends))
        }
        Err(Lost::Several(times)) => Err(times),
        Err(_) => Err(0),
    }
}

struct Telling<'t> {
    said: &'t Said,
    given: &'t Given<'t>,
    /// The fields of records that a pair is of, as `Order.intent`.
    fields: BTreeSet<&'t str>,
    spec: &'t Spec,
    typed: &'t Typed<'t>,
    derived: &'t Derived,
    /// What was found of each `val`, of a specification of the contract's
    /// own.
    vals: Option<Vals>,
    /// The specification's files, each its name and its text.
    files: &'t [(String, String)],
    sources: Sources,
    problems: Vec<String>,
}

impl Telling<'_> {
    fn main(&mut self) {
        let main = &self.said.main;
        let mut defs = self.spec.files.iter().flat_map(|file| &file.defs);
        if !defs.any(|def| def.kind == Kind::Module && def.name == *main) {
            let file = &self.said.file;
            self.problems.push(format!("{file} has no module `{main}`"));
        }
    }

    /// What is wrong with the scenes: one that is no module, one listed
    /// twice, and the main module, which is run without being listed.
    fn scenes(&mut self) {
        let file = &self.said.file;
        let main = &self.said.main;
        let mut seen = BTreeSet::new();
        for scene in &self.said.scenes {
            let module = &scene.module;
            let mut defs = self.spec.files.iter().flat_map(|file| &file.defs);
            let problem = if module == main {
                format!(
                    "model.scenes lists `{module}`, the main module, which is run without \
                         being listed"
                )
            } else if !seen.insert(module) {
                format!("model.scenes lists `{module}` twice")
            } else if !defs.any(|def| def.kind == Kind::Module && def.name == *module) {
                format!("{file} has no module `{module}`, which model.scenes lists")
            } else {
                continue;
            };
            self.problems.push(problem);
        }
    }

    /// What is wrong with the states to reach: one of a property that
    /// has no `val`, one that is no `val` of the specification, one
    /// that is a property's own, which holds in every state, not in one,
    /// and one of a scene that is not run.
    fn reaches(&mut self) {
        let file = &self.said.file;
        let run: Vec<&str> = (self.said.modules().iter())
            .map(|module| module.name)
            .collect();
        for (id, reaches) in &self.said.reaches {
            if !self.said.properties.contains_key(id) {
                self.problems.push(format!(
                    "model.reaches names `{id}`, which model.properties has no `val` for"
                ));
            }
            for reach in reaches {
                let val = reach.val();
                if let Some(scene) = reach.scene().filter(|scene| !run.contains(scene)) {
                    self.problems.push(format!(
                        "model.reaches.{id} has `{val}` in the scene `{scene}`, which is \
                             neither model.main nor a module of model.scenes"
                    ));
                }
                let is_val = (self.spec.def(val)).is_some_and(|(_, def)| def.kind == Kind::Val);
                let problem = if !is_val {
                    format!("{file} has no `val {val}`, which {id} is to reach")
                } else if self.said.properties.values().any(|own| own == val) {
                    format!(
                        "model.reaches.{id} has `{val}`, which model.properties names: a \
                             state to reach is said by a `val` of its own"
                    )
                } else {
                    continue;
                };
                self.problems.push(problem);
            }
        }
    }

    /// What of the specification is not as the contract says of its
    /// actors, its boundaries, its actions and what checks it: a module
    /// or an action it has none of, and a `temporal` left to the
    /// simulator, which follows runs of some length and tells nothing of
    /// what comes to be.
    fn structure(&mut self) {
        let file = &self.said.file;
        // A module, or what the module that is run calls a copy of one.
        let scope = cards::Scope::of(self.spec);
        let is_module = |name: &str| scope.is_module_in(&self.said.main, name);
        let is_action = |name: &str| {
            let name = name.rsplit("::").next().unwrap_or(name);
            (self.spec.def(name)).is_some_and(|(_, def)| def.kind == Kind::Action)
        };
        let mut problems = Vec::new();
        for actor in &self.said.actors {
            if let Some(module) = actor.module.as_ref().filter(|module| !is_module(module)) {
                problems.push(format!(
                    "{file} has no module `{module}`, which model.actors says {} is",
                    actor.id
                ));
            }
        }
        for boundary in &self.said.boundaries {
            for fault in &boundary.faults {
                for action in fault.handled_by.iter().filter(|action| !is_action(action)) {
                    problems.push(format!(
                        "{file} has no action `{action}`, which the fault {} of the boundary \
                             {} is handled by",
                        fault.key(),
                        boundary.id
                    ));
                }
            }
        }
        for action in self.said.actions.keys().filter(|action| !is_action(action)) {
            problems.push(format!(
                "{file} has no action `{action}`, which model.actions names"
            ));
        }
        if self.said.checker == Some(Checker::Sim) {
            for (id, val) in &self.said.properties {
                if self.spec.is_temporal(val) {
                    problems.push(format!(
                        "model.checker is `sim`, and {id} is the `temporal` `{val}`, which \
                             the simulator cannot break: leave `checker` out, or say `tlc`"
                    ));
                }
            }
        }
        self.problems.extend(problems);
    }

    /// The actions the modules that are run choose among, each once, with
    /// what is known of a run that takes it: none where no property is
    /// looked for in the specification, as no run of it is.
    fn takes(&self) -> Vec<Take> {
        let Some(vals) = self
            .vals
            .as_ref()
            .filter(|_| !self.said.properties.is_empty())
        else {
            return Vec::new();
        };
        let mut all: Vec<Take> = Vec::new();
        for module in self.said.modules() {
            let Ok(Some(takes)) = takes_of(self.spec, module.name) else {
                continue;
            };
            let sum = Ran::sum(self.files, module.name);
            for action in takes.actions {
                let known = all.iter().position(|one| one.action == action);
                if known.is_some_and(|nth| all[nth].is == Arrived::Reached) {
                    continue;
                }
                let take = vals.take(&action, module.kept(), module.name, &sum);
                match known {
                    None => all.push(take),
                    Some(nth) if take.is == Arrived::Reached => all[nth] = take,
                    Some(_) => {}
                }
            }
        }
        all
    }

    /// The properties: each of a pattern's, and else each invariant.
    fn properties(&mut self) -> Vec<Property> {
        let given = self.given;
        let ids: Vec<(String, String, Status)> = match given.standings {
            Some(standings) => (standings.iter())
                .map(|one| {
                    let says = given.titles.get(&one.id).cloned().unwrap_or_default();
                    (one.id.clone(), says, one.status)
                })
                .collect(),
            None => (given.invariants.iter())
                .map(|one| (one.id.to_owned(), one.says.to_owned(), one.status))
                .collect(),
        };
        ids.into_iter()
            .map(|(id, says, status)| self.property(id, says, status))
            .collect()
    }

    fn property(&mut self, id: String, says: String, status: Status) -> Property {
        let val = self.said.properties.get(&id).cloned();
        let mut at = None;
        let mut expr = Vec::new();
        let mut stands = objects::Stands::default();
        if let Some(name) = &val {
            if let Some((file, def)) = self.spec.def(name) {
                let text = &self.spec.files[file];
                at = token(file, text, (def.from, def.from), name).ok();
                expr = match self.typed.reading(name) {
                    Some(read) => {
                        let body = (read.body, read.words.len());
                        self.typed.pieces(read, body, &self.fields)
                    }
                    None => self.spec.pieces((file, def), &self.fields),
                };
                stands = self.derived.stands(self.typed, name);
            } else if !self.spec.files.is_empty() {
                let file = &self.said.file;
                self.problems
                    .push(format!("{file} has no `{name}`, which is to say {id}"));
            }
        }
        let reaches = self.said.reaches_of(&id);
        let found_in = |module: Module<'_>| match (&val, &self.vals) {
            (Some(val), Some(vals)) => {
                let mut found = vals.of(val, module.kept(), module.name, self.files);
                // Where it breaks, what it speaks of happened: only a
                // state listed for this module is looked for there.
                if matches!(found.is, Is::Holds | Is::Breaks) {
                    let held = found.is == Is::Holds;
                    let mut sought: Vec<&str> = Vec::new();
                    for reach in reaches {
                        if reach.sought_in(module.name, held) && !sought.contains(&reach.val()) {
                            sought.push(reach.val());
                        }
                    }
                    found.reaches = vals.reaches(&sought, module.kept(), module.name, self.files);
                }
                found
            }
            _ => Found::default(),
        };
        let mut modules = self.said.modules().into_iter();
        let found = modules.next().map_or_default(found_in);
        let scenes: Vec<InScene> = modules
            .filter_map(|module| {
                Some(InScene {
                    module: module.name.to_owned(),
                    says: module.scene?.says().to_owned(),
                    found: found_in(module),
                })
            })
            .collect();
        let breaks = found.is == Is::Breaks || scenes.iter().any(|one| one.found.is == Is::Breaks);
        Property {
            status: if status == Status::NotVerified && breaks && self.given.standings.is_none() {
                Status::Broken
            } else {
                status
            },
            id,
            says,
            kind: match &val {
                Some(val) if self.spec.is_temporal(val) => Speaks::Liveness,
                _ => Speaks::Safety,
            },
            val,
            at,
            expr,
            found,
            scenes,
            reads: stands.reads,
            objects: stands.objects,
            defs: stands.defs,
            reads_parts: Vec::new(),
            terms: Vec::new(),
            bindings: Vec::new(),
            operations: stands.operations,
            switches: Vec::new(),
            switch_not_run: false,
        }
    }

    /// What turning each switch of the specification off alone came to,
    /// and tells each of `properties` those it has to do with.
    fn switches(&self, properties: &mut [Property]) -> Vec<OfSwitch<Broke>> {
        let Some(found) = &self.vals else {
            return Vec::new();
        };
        let modules = self.said.modules();
        let run: Vec<&str> = modules.iter().map(|module| module.name).collect();
        let of = |name: &str| modules.iter().find(|module| module.name == name);
        let kept = |name: &str| of(name).and_then(Module::kept);
        let mut vals: Vec<&str> = Vec::new();
        for val in self.said.properties.values().map(String::as_str) {
            if !vals.contains(&val) {
                vals.push(val);
            }
        }
        let all = Switch::all(self.spec, &run);
        let mut told = Vec::new();
        for switch in &all {
            let on = |module: &str, val: &str| found.of(val, kept(module), module, self.files).is;
            let off = |module: &str, val: &str| {
                found.off(&switch.name, val, kept(module), module, self.files)
            };
            let cells = switch.cells(&vals, &on, &off);
            let whole = switches::judged(&cells).0;
            let steps = |cell: &Cell<'_>| cell.off.map_or_else(Vec::new, |ran| ran.steps.clone());
            let mut breaks = Vec::new();
            for property in properties.iter_mut() {
                let Some(val) = property.val.clone() else {
                    continue;
                };
                let own: Vec<Cell<'_>> = (cells.iter().copied())
                    .filter(|cell| cell.val == val)
                    .collect();
                let (is, broke) = switches::judged(&own);
                // One that breaks without the switch in a module is not
                // tried without it in those after: the switch guards it.
                property.switch_not_run |= is != Switched::Guards && own.iter().any(Cell::untried);
                breaks.extend(broke.iter().map(|cell| Broke {
                    property: property.id.clone(),
                    val: val.clone(),
                    module: cell.module.to_owned(),
                    steps: steps(cell),
                }));
                let has = |operation: &String| {
                    let made_of = self.spec.made_of(operation);
                    made_of.contains(switch.name.as_str())
                };
                // One that guards another property is known for what it
                // is, and one that no operation has says nothing here.
                let open = whole != Switched::Guards && property.operations.iter().any(has);
                if is != Switched::Guards && !open {
                    continue;
                }
                let within = |cell: &Cell<'_>| BrokeIn {
                    module: cell.module.to_owned(),
                    says: (of(cell.module).and_then(|module| module.scene))
                        .map_or(cell.module, |scene| scene.says())
                        .to_owned(),
                    steps: steps(cell),
                };
                property.switches.push(OfSwitch {
                    name: switch.name.clone(),
                    is,
                    breaks: broke.iter().map(within).collect(),
                });
            }
            told.push(OfSwitch {
                name: switch.name.clone(),
                is: whole,
                breaks,
            });
        }
        told
    }

    fn pair(&mut self, pair: &PairSaid, group: Option<Group>, exprs: &[OfVal<'_>]) -> Pair {
        let mut defs: Vec<(&String, &Def)> = Vec::new();
        for symbol in &pair.symbols {
            match self.spec.symbol(symbol) {
                Some((_, def)) => defs.push((symbol, def)),
                None if self.spec.files.is_empty() => {}
                None => self.unknown(symbol, &pair.id),
            }
        }
        if let Some(object) = &pair.object {
            self.object(object, &pair.id);
        }
        let links: Vec<Link> = (pair.links.iter().zip(1..))
            .map(|(link, n)| self.link(pair, link, n))
            .collect();
        let named: Vec<&Place> = pair.links.iter().flat_map(|link| &link.code).collect();
        let watched: Vec<Watched> = (named.iter())
            .map(|place| self.given.watched(place))
            .collect();
        let code = pair.code.clone().or_else(|| {
            let name = named.iter().find_map(|place| place.has.clone())?;
            Some(Named { name, kind: None })
        });
        Pair {
            id: pair.id.clone(),
            group: group.unwrap_or_else(|| {
                let is_state = (defs.first())
                    .is_some_and(|(_, def)| matches!(def.kind, Kind::Var | Kind::Type | Kind::Val));
                if is_state { Group::State } else { Group::Rule }
            }),
            symbols: pair.symbols.clone(),
            quint: match defs.as_slice() {
                [(symbol, def)] if **symbol == def.name && !def.kind.is_rule() => def.says.clone(),
                _ => pair.symbols.join(" · "),
            },
            value: defs.first().and_then(|(_, def)| def.value.clone()),
            code,
            says: pair.says.clone(),
            why: pair.why.clone(),
            map: pair
                .see
                .iter()
                .filter_map(|see| self.given.on_map(see))
                .collect(),
            links,
            state: pair
                .state
                .map_or_else(|| State::Code(Watched::of_all(&watched)), State::Taken),
            test: pair.test.clone(),
            switches: pair.switches.clone(),
            scenarios: self.scenarios(pair),
            affects: Self::affects(&pair.symbols, exprs),
            role: pair.role.clone(),
            object: pair.object.clone(),
        }
    }

    /// That the specification has no `what` named `name`, which `id`
    /// names.
    fn has_no(&mut self, what: &str, name: &str, id: &str) {
        let file = &self.said.file;
        self.problems
            .push(format!("{file} has no {what} `{name}`, for {id}"));
    }

    /// Tells that `object` is none of the specification's, if so.
    fn object(&mut self, object: &str, id: &str) {
        let is_known = self.derived.objects.iter().any(|one| one.name == object);
        if !is_known && !self.spec.files.is_empty() {
            self.has_no("object", object, id);
        }
    }

    /// Where each text of `code` is, which `id` names.
    fn code(&mut self, id: &str, code: &[Place]) -> Vec<Token> {
        if self.given.alone {
            return Vec::new();
        }
        let found = code
            .iter()
            .filter_map(|place| self.sources.token(self.given, id, place));
        found.collect()
    }

    fn lanes(&mut self) -> BTreeMap<String, Lane> {
        let actions = self.said.actions.clone();
        let told = actions.into_iter().map(|(action, mut said)| {
            let code = said.code.take().and_then(|places| {
                let there = self.code(&action, &places);
                (places.is_empty() || !there.is_empty()).then_some(there)
            });
            (action, Lane { said, code })
        });
        told.collect()
    }

    fn stores(&mut self) -> Vec<Store> {
        let said = self.said;
        let told = said.stores.iter().map(|store| Store {
            id: store.id.clone(),
            says: store.says.clone(),
            code: self.code(&store.id, &store.code),
        });
        told.collect()
    }

    fn outside(&mut self) -> Vec<Outside> {
        let said = self.said;
        let told = said.outside.iter().map(|one| {
            self.object(&one.object, &one.id);
            let spec = self.spec;
            let is_action =
                |like: &String| (spec.def(like)).is_some_and(|(_, def)| def.kind == Kind::Action);
            if let Some(like) = one.like.as_ref().filter(|like| !is_action(like))
                && !self.spec.files.is_empty()
            {
                self.has_no("action", like, &one.id);
            }
            Outside {
                id: one.id.clone(),
                object: one.object.clone(),
                kind: one.kind,
                says: one.says.clone(),
                role: one.role.clone(),
                like: one.like.clone(),
                note: one.note.clone(),
                gap_id: one.gap_id.clone(),
                code: self.code(&one.id, &one.code),
            }
        });
        told.collect()
    }

    /// Tells that `property`, which `list` names, is none of the
    /// contract's, if so.
    fn property_of(&mut self, property: &str, list: &str, properties: &[Property]) {
        if !properties.iter().any(|one| one.id == property) {
            self.problems.push(format!(
                "the contract has no property `{property}`, which `{list}` names"
            ));
        }
    }

    fn contrasts(&mut self, properties: &[Property]) -> Vec<Contrast> {
        let said = self.said;
        let told = said.contrasts.iter().map(|one| {
            let id = format!("contrasts of {}", one.property);
            self.property_of(&one.property, "contrasts", properties);
            self.object(&one.object, &id);
            Contrast {
                property: one.property.clone(),
                object: one.object.clone(),
                guard: self.side(&one.guard, &id),
                read: self.side(&one.read, &id),
                same: one.same,
                says: one.says.clone(),
                gap_id: one.gap_id.clone(),
            }
        });
        told.collect()
    }

    fn side(&mut self, side: &SideSaid, id: &str) -> Side {
        let spot = Spot::In(In {
            within: side.within.clone(),
            has: side.has.clone(),
        });
        // The text among the words of its definition, so that each name
        // has its type.
        let typed = self.typed.reading(&side.within);
        let typed = typed.and_then(|read| {
            Some(
                self.typed
                    .pieces(read, read.found(&side.has)?, &self.fields),
            )
        });
        Side {
            at: self.spot(id, &spot),
            expr: typed.unwrap_or_else(|| self.typed.expression(&side.has, &self.fields)),
            within: side.within.clone(),
            says: side.says.clone(),
        }
    }

    /// Tells each store and each gap that is named and is none.
    fn gaps(&mut self, properties: &[Property]) {
        let said = self.said;
        let links = || {
            let pairs = said.all();
            pairs.flat_map(|pair| pair.links.iter().map(move |link| (pair, link)))
        };
        for (pair, link) in links() {
            let store = link.store.as_ref();
            let unknown = store.filter(|store| !said.stores.iter().any(|one| one.id == **store));
            if let Some(store) = unknown {
                let id = &pair.id;
                self.problems
                    .push(format!("the contract has no store `{store}`, for {id}"));
            }
        }
        let of_links = links().filter_map(|(_, link)| link.gap_id.as_deref());
        let of_outside = said.outside.iter().filter_map(|one| one.gap_id.as_deref());
        let of_contrasts = said
            .contrasts
            .iter()
            .filter_map(|one| one.gap_id.as_deref());
        let known: BTreeSet<&str> = of_links.chain(of_outside).chain(of_contrasts).collect();
        for one in &said.unverified {
            self.property_of(&one.property, "unverified", properties);
            if let Some(gap) = one.gap_id.as_deref().filter(|gap| !known.contains(gap)) {
                self.problems.push(format!(
                    "no link, entry of `outside` or contrast has the gap `{gap}`, which \
                         `unverified` names"
                ));
            }
        }
    }

    fn unknown(&mut self, symbol: &str, id: &str) {
        let file = &self.said.file;
        self.problems
            .push(format!("{file} has no `{symbol}`, for {id}"));
    }

    /// The scenarios the pair decides: those it names, and those of its
    /// switches.
    fn scenarios(&mut self, pair: &PairSaid) -> Vec<String> {
        let standings = self.given.standings.unwrap_or_default();
        let known = standings.iter().flat_map(|one| &one.scenarios);
        let mut all = pair.scenarios.clone();
        for scenario in &pair.scenarios {
            if !known.clone().any(|one| one.id == Some(scenario.as_str())) {
                let id = &pair.id;
                self.problems.push(format!(
                    "the contract's pattern has no scenario `{scenario}`, for {id}"
                ));
            }
        }
        for switch in &pair.switches {
            if let Some(scenarios) = (self.given.decided_by)(switch) {
                all.extend(scenarios);
            } else {
                let id = &pair.id;
                self.problems.push(format!(
                    "the contract's pattern has no switch `{switch}`, for {id}"
                ));
            }
        }
        let mut seen = BTreeSet::new();
        all.retain(|scenario| seen.insert(scenario.clone()));
        all
    }

    fn affects(symbols: &[String], exprs: &[OfVal<'_>]) -> Vec<Affects> {
        let each = exprs.iter().filter_map(|(property, named)| {
            let direct = symbols.iter().any(|one| named.contains_key(one.as_str()));
            let reached = named.iter().filter(|(_, behind)| {
                let mut symbols = symbols.iter();
                symbols.any(|symbol| behind.contains(defined(symbol)))
            });
            let through: Vec<String> = if direct {
                Vec::new()
            } else {
                reached.map(|(of, _)| (*of).to_owned()).collect()
            };
            (direct || !through.is_empty()).then(|| Affects {
                property: (*property).to_owned(),
                direct,
                through,
            })
        });
        each.collect()
    }

    fn link(&mut self, pair: &PairSaid, link: &LinkSaid, n: usize) -> Link {
        for symbol in &link.symbols {
            let is_known = self.spec.files.is_empty() || self.spec.symbol(symbol).is_some();
            if !is_known && !pair.symbols.contains(symbol) {
                self.unknown(symbol, &pair.id);
            }
        }
        let quint = link
            .quint
            .iter()
            .filter_map(|spot| self.spot(&pair.id, spot));
        let quint = quint.collect();
        Link {
            n,
            says: link.says.clone(),
            quint,
            code: self.code(&pair.id, &link.code),
            note: link.note.clone(),
            tag: link.tag.clone(),
            gap: link.gap,
            symbols: link.symbols.clone(),
            role: link.role,
            gap_id: link.gap_id.clone(),
            store: link.store.clone(),
        }
    }

    /// Where `spot`, which `id` names, is in the specification.
    fn spot(&mut self, id: &str, spot: &Spot) -> Option<Token> {
        let (has, within) = match spot {
            Spot::Text(has) => (has, None),
            Spot::In(said) => (&said.has, Some(&said.within)),
        };
        let mut times = 0;
        let found = if let Some(name) = within {
            self.spec.within(name).and_then(|(file, def)| {
                let text = &self.spec.files[file];
                let found = token(file, text, (def.from, def.to), has);
                found.map_err(|more| times = more).ok()
            })
        } else {
            let all = self.spec.files.iter().enumerate();
            let all = all.map(|(place, file)| token(place, file, (1, file.lines.len()), has));
            let all: Vec<Result<Token, usize>> = all.collect();
            times = all.iter().map(|one| one.err().unwrap_or(1)).sum();
            all.into_iter().find_map(Result::ok).filter(|_| times == 1)
        };
        if found.is_none() && !self.spec.files.is_empty() {
            let file = &self.said.file;
            let place = match within {
                Some(within) => format!("`{within}` of {file}"),
                None => file.clone(),
            };
            self.problems.push(match times {
                0 => format!("`{has}` is not in {place}, for {id}"),
                _ => format!(
                    "`{has}` is in {place} {times} times, for {id}: name the definition it \
                         is in, or more of its line"
                ),
            });
        }
        found
    }

    fn seen(&self, seen: &Observed) -> Seen {
        let quint = self.typed.expression(&seen.quint, &self.fields);
        let symbols: BTreeSet<String> = quint.iter().filter_map(|one| one.symbol.clone()).collect();
        Seen {
            id: seen.id.clone(),
            symbols: symbols.into_iter().collect(),
            quint,
            by: seen.by.clone(),
            says: seen.says.clone(),
        }
    }
}

impl Given<'_> {
    fn watched(&self, place: &Place) -> Watched {
        let (file, _) = place.parts();
        grounds::watched(
            file,
            place.has.is_some(),
            place.comment,
            self.measured,
            self.watch,
        )
    }

    fn on_map(&self, see: &Ref) -> Option<OnMap> {
        let (kind, id, to) = match see {
            Ref::Node(id) => ("node", id, None),
            Ref::State(id) => ("state", id, None),
            Ref::Place(id) => ("place", id, None),
            Ref::Line([from, to]) => ("line", from, Some(to.clone())),
            Ref::Code(_) => return None,
        };
        let link = self.atlas.link(see);
        Some(OnMap {
            kind,
            id: id.clone(),
            to,
            name: link.text,
            missing: link.missing,
        })
    }
}

/// The files of the code that are named, each read once.
#[derive(Default)]
struct Sources(Vec<OfCode>);

struct OfCode {
    file: String,
    /// Its path and its lines, or why it is not read.
    read: Result<(std::path::PathBuf, Vec<String>), String>,
    /// The lines named of it, from 1.
    named: BTreeSet<usize>,
    watch: Vec<Watched>,
    problems: Vec<String>,
    /// The same, each with the pair that names it.
    each: Vec<String>,
    of: BTreeSet<String>,
    lost: BTreeSet<String>,
}

impl Sources {
    /// Where the text that `place` names is now: in its lines, or else
    /// where in the file it is once.
    fn token(&mut self, given: &Given<'_>, pair: &str, place: &Place) -> Option<Token> {
        let (file, lines) = place.parts();
        let nth = self.0.iter().position(|one| one.file == file);
        let nth = nth.unwrap_or_else(|| {
            let read = grounds::text(&given.places.within.join(file), given.places.root);
            self.0.push(OfCode {
                file: file.to_owned(),
                read: read
                    .map(|(path, text)| (path, text.lines().map(str::to_owned).collect()))
                    .map_err(|why| why.says(file)),
                named: BTreeSet::new(),
                watch: Vec::new(),
                problems: Vec::new(),
                each: Vec::new(),
                of: BTreeSet::new(),
                lost: BTreeSet::new(),
            });
            self.0.len() - 1
        });
        let of_code = &mut self.0[nth];
        of_code.watch.push(given.watched(place));
        of_code.of.insert(pair.to_owned());
        let Ok((_, text)) = &of_code.read else {
            of_code.lost.insert(pair.to_owned());
            return None;
        };
        let found = found(text, lines, place.has.as_deref()).and_then(|(line, from, to)| {
            let Some(ends) = &place.until else {
                return Ok((line, from, to, None));
            };
            let after = line..=(line + FAR).min(text.len());
            let mut after = after.filter(|n| text[n - 1].trim_start().starts_with(ends.as_str()));
            let last = after.next().ok_or_else(|| Lost::Open(ends.clone()))?;
            Ok((line, from, to, Some(last)))
        });
        match found {
            Ok((line, from, to, until)) => {
                of_code.named.insert(line);
                if let (Some((from, to)), None) = (lines, &place.has) {
                    of_code.named.extend(from..=to.min(text.len()));
                }
                of_code
                    .named
                    .extend(until.into_iter().flat_map(|last| line..=last));
                Some(Token {
                    until,
                    ..Token::in_line(nth, line, &text[line - 1], from, to)
                })
            }
            Err(why) => {
                let has = place.has.as_deref().unwrap_or_default();
                of_code.problems.push(why.says(file, has, None));
                let named = why.says(file, has, Some(pair));
                if !of_code.each.contains(&named) {
                    of_code.each.push(named);
                }
                of_code.lost.insert(pair.to_owned());
                None
            }
        }
    }

    fn told(self, given: &Given<'_>) -> Vec<Source> {
        let told = self.0.into_iter().map(|one| {
            let (path, text) = match one.read {
                Ok((path, text)) => (Some(path), text),
                Err(why) => {
                    let pairs: Vec<&str> = one.lost.iter().map(String::as_str).collect();
                    let each = format!("{}, for {}", why, pairs.join(", "));
                    return Source {
                        file: one.file,
                        path: None,
                        href: None,
                        watch: Watched::of_all(&one.watch),
                        lines: Vec::new(),
                        problem: Some(why),
                        of: one.of,
                        lost: one.lost,
                        each: vec![each],
                    };
                }
            };
            let shown: BTreeSet<usize> = (one.named.iter())
                .flat_map(|line| line.saturating_sub(AROUND).max(1)..=line + AROUND)
                .filter(|line| *line <= text.len())
                .collect();
            let language = (path.as_deref())
                .filter(|_| !given.alone)
                .and_then(Language::of_path);
            let mut colors =
                colors::of_lines(language, &text.join("\n"), shown.iter().map(|n| n - 1))
                    .map(Vec::into_iter);
            let first = one.named.first().copied().unwrap_or(1);
            let from_root = path.as_deref().and_then(|path| {
                let path = path.strip_prefix(given.places.root).ok()?;
                Some(path.to_str()?.to_owned())
            });
            Source {
                path: from_root.filter(|_| !given.alone),
                href: path
                    .filter(|_| !given.alone)
                    .map(|path| format!("cox://open{}#L{first}", path.display())),
                file: one.file,
                watch: Watched::of_all(&one.watch),
                lines: (shown.into_iter())
                    .map(|n| Line {
                        n,
                        text: text[n - 1].clone(),
                        colors: colors.as_mut().and_then(Iterator::next),
                    })
                    .collect(),
                problem: (!one.problems.is_empty()).then(|| one.problems.join("; ")),
                of: one.of,
                lost: one.lost,
                each: one.each,
            }
        });
        told.collect()
    }
}

/// Why a text of the code is not found.
enum Lost {
    /// The file has this many lines, and fewer than are named.
    Short(usize),
    Gone,
    /// It is there this many times.
    Several(usize),
    /// No line near after it begins with this, which is to end what it
    /// begins.
    Open(String),
}

impl Lost {
    /// Why, in a sentence: with the `pair` that names the text, where each
    /// is told on its own.
    fn says(&self, file: &str, has: &str, pair: Option<&str>) -> String {
        let of = pair.map_or_else(String::new, |id| format!(", for {id}"));
        match self {
            Self::Short(lines) => format!("{file} has only {lines} lines{of}"),
            Self::Gone => format!("`{has}` is not in {file} any more{of}"),
            Self::Open(ends) => {
                format!("no line of {file} begins with `{ends}` in the {FAR} after `{has}`{of}")
            }
            Self::Several(times) => {
                format!("`{has}` is in {file} {times} times{of}: say its lines, as `{file}:22-26`")
            }
        }
    }
}

/// Where `has` is in `text`: its line, from 1, and the bytes of that. Of
/// a text of several lines, the first is what is found. With no text, it
/// is the first of `lines`.
fn found(
    text: &[String],
    lines: Option<(usize, usize)>,
    has: Option<&str>,
) -> Result<(usize, usize, usize), Lost> {
    let Some(has) = has else {
        let (from, _) = lines.unwrap_or((1, 1));
        let line = text.get(from - 1).ok_or(Lost::Short(text.len()))?;
        let indent = line.len() - line.trim_start().len();
        return Ok((from, indent, line.trim_end().len().max(indent)));
    };
    let mut parts = has.split('\n');
    let head = parts.next().unwrap_or_default();
    let rest: Vec<&str> = parts.collect();
    let goes_on = |n: usize| {
        let after = rest.iter().enumerate();
        let last = rest.len();
        let mut after = after.map(|(nth, part)| {
            let line = text.get(n + nth);
            line.is_some_and(|line| {
                if nth + 1 == last {
                    line.starts_with(part)
                } else {
                    line == part
                }
            })
        });
        after.all(|is| is)
    };
    let all = text.iter().zip(1..).flat_map(|(line, n)| {
        let at = quint::whole_words(line, head);
        at.filter(move |at| rest_is_empty(has) || at + head.len() == line.len())
            .map(move |at| (n, at, at + head.len()))
    });
    let all: Vec<(usize, usize, usize)> = all.filter(|(n, ..)| goes_on(*n)).collect();
    let near = lines.and_then(|(from, to)| {
        let mut near = all.iter().filter(|(n, ..)| (from..=to).contains(n));
        near.next()
    });
    match (near, all.as_slice()) {
        (Some(near), _) => Ok(*near),
        (None, [only]) => Ok(*only),
        (None, []) => Err(Lost::Gone),
        (None, several) => Err(Lost::Several(several.len())),
    }
}

fn rest_is_empty(has: &str) -> bool {
    !has.contains('\n')
}
