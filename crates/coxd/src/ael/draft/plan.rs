//! What is to be drawn of a repository: worked out by rule from its
//! facts, and from what the agent says where a rule's answer is wrong
//! or the files cannot say. Every rule of what is a container, a
//! library or a store, of how ids are made, who owns which files and
//! which lines are drawn is here, so that the same facts and the same
//! meaning give the same plan.

mod lines;
mod owns;
mod roles;
mod stores;

pub(crate) use self::lines::reaching;
pub(crate) use self::owns::glob;

use std::collections::{BTreeMap, BTreeSet};

use serde::Serialize;

use super::facts::known::{snake, words};
use super::facts::{Facts, StoreKind, base, key_of};
use super::meaning::{self, Meaning, Problem, Role};

/// What a candidate is among the repository's files.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize)]
#[serde(rename_all = "snake_case")]
pub(crate) enum CandidateKind {
    Program,
    Package,
    Deployment,
    Store,
    Loose,
    Folder,
    Outside,
}

/// Something of the repository that may be a box of the map, with what
/// it is and why.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub(crate) struct Candidate {
    pub key: String,
    pub kind: CandidateKind,
    /// What it is, in a few words.
    pub what: String,
    pub role: Role,
    pub why: String,
    /// Whether the agent said the role.
    pub said: bool,
}

/// A name and what it stands for.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize)]
pub(crate) struct Named {
    pub id: String,
    pub title: String,
    pub statement: String,
}

/// A box inside the system: something that runs, or a store.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub(crate) struct Container {
    #[serde(flatten)]
    pub named: Named,
    /// The candidate it is.
    pub key: String,
    pub runtime: Option<String>,
    pub icon: String,
    pub place: (String, String),
    pub store: Option<StoreKind>,
    /// The folders and files it owns.
    pub owns: Vec<String>,
    /// How many source files `ael` reads are its own.
    pub files: usize,
    /// The folder of the package its code is in.
    #[serde(skip)]
    pub code: Option<String>,
}

/// A person, or a system outside.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub(crate) struct Around {
    #[serde(flatten)]
    pub named: Named,
    pub person: bool,
    pub icon: Option<String>,
}

/// What crosses the lines to one component.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub(crate) struct Interface {
    #[serde(flatten)]
    pub named: Named,
    pub mechanism: String,
    pub protocol: Option<String>,
    pub direction: String,
    pub sync: String,
    pub irreversible: bool,
    /// The components that cross it, and the one that answers.
    pub callers: BTreeSet<String>,
    pub to: String,
}

/// A line, from the end that starts the exchange.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize)]
pub(crate) struct Line {
    pub from: String,
    pub to: String,
    pub purpose: String,
    pub via: Option<String>,
}

/// A part of a container: folders of its source.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub(crate) struct Part {
    #[serde(flatten)]
    pub named: Named,
    pub folders: Vec<String>,
}

/// A library that is a box: one with a responsibility and a structure
/// of its own, drawn inside each container whose parts use it.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub(crate) struct Library {
    #[serde(flatten)]
    pub named: Named,
    /// The candidate it is.
    pub key: String,
    /// The folders and files it owns.
    pub owns: Vec<String>,
}

/// What is to be drawn.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize)]
pub(crate) struct Plan {
    pub candidates: Vec<Candidate>,
    pub system: Named,
    /// The folders and files the system owns itself: what its
    /// containers share.
    pub system_owns: Vec<String>,
    pub containers: Vec<Container>,
    /// The libraries that are boxes.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub libraries: Vec<Library>,
    pub around: Vec<Around>,
    pub interfaces: Vec<Interface>,
    pub lines: Vec<Line>,
    /// The parts of each container that has some, by its id.
    pub parts: BTreeMap<String, Vec<Part>>,
    pub ignore: Vec<String>,
    /// What was taken on the agent's word, and what the rules left
    /// undone.
    pub notes: Vec<String>,
    /// The containers whose code starts each program the facts tell of,
    /// by the key of the program's trace: told, and not part of what is
    /// drawn.
    #[serde(skip)]
    pub starters: BTreeMap<String, Vec<String>>,
}

/// Why no plan was made of a meaning.
#[derive(Debug)]
pub(crate) struct Refused {
    /// What is wrong with the meaning.
    pub problems: Vec<Problem>,
    /// The plan as it stands with what is wrong: none of a meaning that
    /// does not read.
    pub plan: Option<Box<Plan>>,
}

impl Refused {
    /// What is wrong, each as its sentence.
    pub(crate) fn told(&self) -> Vec<String> {
        let told = self.problems.iter().map(|problem| problem.told.clone());
        told.collect()
    }
}

/// Whether the package in `dir` is left out, by `candidates`: what its
/// code says is then no trace of a store or of a system outside.
pub(crate) fn left_out(candidates: &[Candidate], dir: &str) -> bool {
    let key = key_of(dir);
    let own = candidates.iter().find(|candidate| candidate.key == key);
    own.is_some_and(|candidate| candidate.role == Role::LeftOut)
}

/// The id `wanted`, or, where one of `taken` is it, with `word` after
/// it, and with a number after that where that is taken too. `taken`
/// has it from then on.
pub(crate) fn free(taken: &mut BTreeSet<String>, wanted: &str, word: &str) -> String {
    let moved = format!("{wanted}_{word}");
    let numbered = (2..).map(|nth| format!("{moved}_{nth}"));
    let mut ids = [wanted.to_owned(), moved.clone()]
        .into_iter()
        .chain(numbered);
    let id = ids.find(|id| !taken.contains(id)).unwrap_or(moved);
    taken.insert(id.clone());
    id
}

/// How many source files a container owns before it is split into
/// parts.
pub(crate) const LARGE: usize = 40;

/// The most parts a container has.
const PARTS: usize = 9;

/// What a rule is given to work with, and what it tells.
pub(crate) struct Rules<'f> {
    pub facts: &'f Facts,
    pub meaning: &'f Meaning,
    /// Whether a title or a statement the meaning lacks is made from
    /// the id, and a component with no line is let be.
    pub defaults: bool,
    pub problems: Vec<Problem>,
    pub notes: Vec<String>,
}

/// `id` as a title: its words, the first with a capital.
pub(crate) fn titled(id: &str) -> String {
    let said = words(id).join(" ");
    let mut letters = said.chars();
    letters.next().map_or_else(String::new, |first| {
        first.to_ascii_uppercase().to_string() + letters.as_str()
    })
}

impl Rules<'_> {
    /// Tells that `told` is wrong with the meaning, of the box `about`,
    /// or of the meaning as a whole when that is empty.
    pub(crate) fn wrong(&mut self, about: &str, told: String) {
        self.problems.push(Problem::of(about, told));
    }

    /// Tells `told` of the box `about`, which the meaning is to settle:
    /// a problem, or with defaults only a note.
    pub(crate) fn unsettled(&mut self, about: &str, told: String) {
        if self.defaults {
            self.notes.push(told);
        } else {
            self.wrong(about, told);
        }
    }

    /// The containers the rules take to `verb` the box `id`, a trace
    /// of which is in each package of `seen`, told with the ids of the
    /// containers it is the code of. The code of one container says
    /// that container. Code several share says none of them: who does
    /// is then asked for at `path` of the meaning, and with defaults it
    /// is each of them.
    pub(crate) fn using(
        &mut self,
        path: &str,
        id: &str,
        verb: &str,
        seen: &[(String, Vec<String>)],
    ) -> Vec<String> {
        let mut users: BTreeSet<String> = BTreeSet::new();
        let mut shared: BTreeSet<String> = BTreeSet::new();
        for (package, holders) in seen {
            if holders.len() < 2 || self.defaults {
                users.extend(holders.iter().cloned());
            }
            if holders.len() >= 2 {
                let package = super::facts::key_of(package);
                shared.insert(format!(
                    "`{package}`, code that {} share",
                    holders.join(", ")
                ));
            }
        }
        if !shared.is_empty() {
            let shared: Vec<String> = shared.into_iter().collect();
            let seen = shared.join(", and in ");
            let told = if self.defaults {
                format!(
                    "`{id}` is seen in {seen}: a line is drawn from each for now, so say \
                     which of them {verb} it, in `{path}`"
                )
            } else {
                format!(
                    "`{path}` is missing, and `{id}` is seen in {seen}: say which of them {verb} it"
                )
            };
            self.unsettled(id, told);
        }
        users.into_iter().collect()
    }

    /// Tells that `given`, named at `path` of the meaning as a `what`
    /// of the box `of`, holds no trace of it, which `reaching` do.
    pub(crate) fn unreached(
        &mut self,
        path: &str,
        given: &str,
        of: &str,
        what: &str,
        reaching: &[String],
    ) {
        let told = format!(
            "`{path}` is \"{given}\", whose code holds no trace of `{of}`: a {what} is a \
             container the trace's file is in, or that depends on the package it is in, \
             which are: {}",
            reaching.join(", ")
        );
        self.wrong(of, told);
    }

    /// The name of what the meaning says as `title` and `statement` at
    /// `path`, with the id `id`: a `what` of the system `of`.
    pub(crate) fn named(
        &mut self,
        path: &str,
        id: &str,
        what: &str,
        of: &str,
        title: Option<&String>,
        statement: Option<&String>,
    ) -> Named {
        let mut said = |field: &str, given: Option<&String>, made: String| {
            let given = given
                .map(|given| given.trim())
                .filter(|given| !given.is_empty());
            if given.is_none() && !self.defaults {
                let told =
                    format!("`{path}.{field}` is missing: say the {field} of the {what} `{id}`");
                self.problems.push(Problem::of(id, told));
            }
            given.map_or(made, str::to_owned)
        };
        let made = titled(id);
        let title = said("title", title, made.clone());
        let placeholder = format!(
            "{made} is a {what} of {of} that Cox drafted from the files of the repository \
             and nobody has described yet."
        );
        Named {
            id: id.to_owned(),
            statement: said("statement", statement, placeholder),
            title,
        }
    }
}

impl Plan {
    /// The plan of `facts` as `meaning` says, with `read` answering the
    /// text of a file of the repository.
    ///
    /// # Errors
    ///
    /// What is wrong with the meaning, each a sentence the agent can
    /// act on.
    pub fn of(
        facts: &Facts,
        meaning: &Meaning,
        defaults: bool,
        read: &dyn Fn(&str) -> Option<String>,
    ) -> Result<Self, Refused> {
        let mut rules = Rules {
            facts,
            meaning,
            defaults,
            problems: meaning.words(),
            notes: Vec::new(),
        };
        // A folder's name with no letter or digit of ASCII makes no id.
        let named = Some(snake(&facts.name)).filter(|id| !id.is_empty());
        let named = named.unwrap_or_else(|| "system".to_owned());
        let system_id = meaning.system.id.clone().unwrap_or(named);
        let chosen = roles::ruled(&mut rules);
        let mut drafts = roles::drafts(&mut rules, &chosen, &system_id);
        ids(&mut drafts, &system_id);
        let stores = stores::found(&rules, &chosen, &drafts);

        let system = rules.named(
            "system",
            &system_id,
            "system",
            "this repository",
            meaning.system.title.as_ref(),
            meaning.system.statement.as_ref(),
        );
        let mut plan = Self {
            candidates: chosen.candidates.clone(),
            system,
            ..Self::default()
        };
        for draft in &drafts {
            let said = meaning.containers.get(&draft.id);
            let path = format!("containers.{}", draft.id);
            let named = rules.named(
                &path,
                &draft.id,
                "container",
                &plan.system.title,
                said.and_then(|said| said.title.as_ref()),
                said.and_then(|said| said.statement.as_ref()),
            );
            let place = said.and_then(|said| said.place.as_ref());
            let place = place.map_or_else(
                || (draft.id.clone(), named.title.clone()),
                |place| (place.id.clone(), place.name.clone()),
            );
            plan.containers.push(Container {
                named,
                key: draft.key.clone(),
                runtime: (said.and_then(|said| said.runtime.clone())).or(draft.runtime.clone()),
                icon: (said.and_then(|said| said.icon.clone()))
                    .unwrap_or_else(|| draft.icon.to_owned()),
                place,
                store: None,
                owns: Vec::new(),
                files: 0,
                code: draft.code.clone(),
            });
        }
        for id in meaning.containers.keys() {
            if !drafts.iter().any(|draft| draft.id == *id) {
                let ids = drafts.iter().map(|draft| draft.id.as_str());
                let path = format!("containers.{id}");
                let told = meaning::unknown(&path, id, "container's id", ids);
                rules.wrong("", told);
            }
        }
        libraries(&mut rules, &mut plan, &chosen, &drafts);
        owns::claimed(&mut rules, &mut plan, &chosen, &drafts);
        let kept = stores::planned(&mut rules, &mut plan, &drafts, &stores);
        lines::drawn(&mut rules, &mut plan, &drafts, &kept, read);
        parts(&mut rules, &mut plan);
        lines::parted(&rules, &mut plan);
        lines::shared(&mut rules, &mut plan);
        lines::lonely(&mut rules, &plan);

        for (id, given) in plan.given() {
            if let [first, more @ ..] = given.as_slice()
                && !more.is_empty()
            {
                let told = format!(
                    "the id `{id}` is given to {first} and to {}: every component has an id \
                     of its own. The id of a person, and of an entry of `outside` that takes \
                     one, is yours, so give it another. Two the rules made are parted by a \
                     role in `roles` that makes one of them no box of its own, or by an entry \
                     of `outside` that puts a system outside together with another under an \
                     id you give",
                    more.join(" and to ")
                );
                rules.problems.push(Problem::of(&id, told));
            }
        }
        plan.notes = rules.notes;
        if rules.problems.is_empty() {
            Ok(plan)
        } else {
            Err(Refused {
                problems: rules.problems,
                plan: Some(Box::new(plan)),
            })
        }
    }

    /// What each id of the plan is given to, in the order the ids are
    /// made in: the system, the containers and the stores, the
    /// libraries that are boxes, what is around the system, then the
    /// parts.
    fn given(&self) -> BTreeMap<String, Vec<String>> {
        let system = [(&self.system.id, "the system".to_owned())];
        let containers = self.containers.iter().map(|one| {
            let what = if one.store.is_some() {
                "store"
            } else {
                "container"
            };
            (&one.named.id, format!("the {what} of `{}`", one.key))
        });
        let libraries = self.libraries.iter();
        let libraries =
            libraries.map(|one| (&one.named.id, format!("the library of `{}`", one.key)));
        let around = self.around.iter().map(|one| {
            let what = if one.person {
                "a person"
            } else {
                "a system outside"
            };
            (&one.named.id, what.to_owned())
        });
        let parts = self.parts.iter().flat_map(|(container, parts)| {
            let ids = parts.iter().map(|part| &part.named.id);
            ids.map(move |id| (id, format!("a part of `{container}`")))
        });
        let mut given: BTreeMap<String, Vec<String>> = BTreeMap::new();
        for (id, what) in system
            .into_iter()
            .chain(containers)
            .chain(libraries)
            .chain(around)
            .chain(parts)
        {
            given.entry(id.clone()).or_default().push(what);
        }
        given
    }

    /// The container, or store, with the id `id`.
    pub(crate) fn container(&self, id: &str) -> Option<&Container> {
        self.containers.iter().find(|one| one.named.id == id)
    }

    /// The title of the component `id`.
    pub(crate) fn title<'a>(&'a self, id: &'a str) -> &'a str {
        let containers = self.containers.iter().map(|container| &container.named);
        let around = self.around.iter().map(|around| &around.named);
        let parts = self.parts.values().flatten().map(|part| &part.named);
        let libraries = self.libraries.iter().map(|library| &library.named);
        let mut all =
            (containers.chain(around).chain(parts).chain(libraries)).chain([&self.system]);
        all.find(|named| named.id == id)
            .map_or(id, |named| named.title.as_str())
    }
}

/// Makes each candidate of `chosen` that the meaning says a
/// `shared_library` a library of `plan`, with an id that is none of
/// `drafts`: one that two or more containers depend on, or its code is
/// its one user's.
fn libraries(rules: &mut Rules<'_>, plan: &mut Plan, chosen: &roles::Ruled, drafts: &[Draft]) {
    let facts = rules.facts;
    let meaning = rules.meaning;
    let mut taken: BTreeSet<String> = drafts.iter().map(|draft| draft.id.clone()).collect();
    taken.insert(plan.system.id.clone());
    let shared = chosen.candidates.iter();
    for candidate in shared.filter(|candidate| candidate.role == Role::SharedLibrary) {
        let key = candidate.key.as_str();
        let dir = if key == "." { "" } else { key };
        let users = owns::users(facts, drafts, dir);
        if users.len() < 2 {
            let alone = users.iter().next().map(|at| drafts[*at].id.as_str());
            let whose = alone.map_or_else(
                || "no container depends on it".to_owned(),
                |alone| format!("`{alone}` alone depends on it, so its code is that container's"),
            );
            let told = format!(
                "`roles` says `{key}` a \"shared_library\", and {whose}: a library is a box \
                 where two or more containers link it. Say \"library\" of it"
            );
            rules.wrong("", told);
        }
        let package = facts.package(dir);
        let wanted = package.map_or_else(|| snake(base(key)), |package| snake(&package.name));
        let wanted = Some(wanted).filter(|id| !id.is_empty());
        let wanted = wanted.unwrap_or_else(|| "library".to_owned());
        let id = free(&mut taken, &wanted, "library");
        let said = meaning.libraries.get(&id);
        let named = rules.named(
            &format!("libraries.{id}"),
            &id,
            "library",
            &plan.system.title,
            said.and_then(|said| said.title.as_ref()),
            said.and_then(|said| said.statement.as_ref()),
        );
        if said.is_some_and(|said| said.id.is_some()) {
            let told = format!(
                "`libraries.{id}.id` is given: a library's id is made by rule, as a \
                 container's is, so take the `id` out and say its name in `title`"
            );
            rules.wrong(&id, told);
        }
        plan.libraries.push(Library {
            named,
            key: key.to_owned(),
            owns: Vec::new(),
        });
    }
    for id in meaning.libraries.keys() {
        if !plan.libraries.iter().any(|library| library.named.id == *id) {
            let ids = plan
                .libraries
                .iter()
                .map(|library| library.named.id.as_str());
            let path = format!("libraries.{id}");
            let told = meaning::unknown(&path, id, "id of a library that is a box", ids);
            rules.wrong("", told);
        }
    }
}

/// How a draft came to be a container.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) enum Origin {
    /// A program, a package or a folder: it keeps its id where two are
    /// equal.
    Code,
    /// A deployment of a program, which takes its deployed name then.
    Deployment,
}

/// A container before it has its id.
#[derive(Clone, Debug)]
pub(crate) struct Draft {
    /// The candidate it is.
    pub key: String,
    pub origin: Origin,
    /// The ids it may have, the one the rules prefer first.
    pub names: Vec<String>,
    /// The id the rules give it.
    pub id: String,
    /// The folder of the package its code is in.
    pub code: Option<String>,
    pub runtime: Option<String>,
    pub icon: &'static str,
}

/// Gives each of `names`, the ids something may have in the order the
/// rules prefer them, one that is its own and none of `taken`: where
/// two would be equal, those of the later `origin` move to their next
/// name first, and what is still equal takes a number.
pub(crate) fn distinct(names: &[(Vec<String>, Origin)], taken: &BTreeSet<String>) -> Vec<String> {
    let mut at = vec![0_usize; names.len()];
    let name = |of: usize, at: &[usize]| names[of].0[at[of]].clone();
    for _ in 0..names.len() * 4 + 4 {
        let mut same: BTreeMap<String, Vec<usize>> = BTreeMap::new();
        for of in 0..names.len() {
            same.entry(name(of, &at)).or_default().push(of);
        }
        let mut moved = false;
        for (id, group) in &same {
            let taken = taken.contains(id);
            if group.len() < 2 && !taken {
                continue;
            }
            let more = |of: &&usize| at[**of] + 1 < names[**of].0.len();
            let last = group.iter().filter(more).map(|of| names[*of].1).max();
            let all_code = group.iter().all(|of| names[*of].1 == Origin::Code);
            for of in group.iter().filter(more).copied().collect::<Vec<_>>() {
                // Of a program and its deployment, the program keeps
                // its name.
                if taken || all_code || Some(names[of].1) == last && last != Some(Origin::Code) {
                    at[of] += 1;
                    moved = true;
                }
            }
        }
        if !moved {
            break;
        }
    }
    let mut given: BTreeSet<String> = taken.clone();
    (0..names.len())
        .map(|of| {
            let wanted = name(of, &at);
            let mut id = wanted.clone();
            let mut nth = 2;
            while !given.insert(id.clone()) {
                id = format!("{wanted}_{nth}");
                nth += 1;
            }
            id
        })
        .collect()
}

/// Gives each of `drafts` its id, by rule alone: the name the rules
/// prefer for it, its next where two would be equal or one the system's
/// `system`, and a number after it where that is equal still.
fn ids(drafts: &mut [Draft], system: &str) {
    let taken = BTreeSet::from([system.to_owned()]);
    let names: Vec<(Vec<String>, Origin)> = (drafts.iter())
        .map(|draft| (draft.names.clone(), draft.origin))
        .collect();
    for (draft, id) in drafts.iter_mut().zip(distinct(&names, &taken)) {
        draft.id = id;
    }
}

/// The folders of `folders`, of a container whose source starts at
/// `root`, that its parts are taken from: those directly under the
/// source that are no folder of helpers, or, where fewer than three
/// are, those under the largest of them.
fn bases<'f>(folders: &[&'f super::facts::Folder], root: &str) -> Vec<&'f super::facts::Folder> {
    const HELPERS: [&str; 12] = [
        "lib", "libs", "util", "utils", "shared", "common", "helpers", "ui", "kit", "types",
        "styles", "assets",
    ];
    let helps = |folder: &&super::facts::Folder| {
        HELPERS.contains(&base(&folder.path))
            || !super::facts::known::hints(&folder.path[root.len()..], "").is_empty()
    };
    let under = |at: &str| -> Vec<&'f super::facts::Folder> {
        let directly = folders.iter().filter(|folder| {
            super::facts::folder(&folder.path) == at && super::facts::within(at, &folder.path)
        });
        directly.filter(|folder| !helps(folder)).copied().collect()
    };
    let first = under(root);
    if first.len() >= 3 {
        return first;
    }
    let largest = first
        .iter()
        .max_by_key(|folder| (folder.files, &folder.path));
    let second = largest.map_or_else(Vec::new, |largest| under(&largest.path));
    if second.len() >= 2 { second } else { first }
}

/// The folder the owned path `own` names, the root as the empty path.
fn dir(own: &str) -> &str {
    if own == "." { "" } else { own }
}

/// The folders of the container `container` of `plan` a part may be:
/// those of its source it owns, but one whose every source file is
/// another container's, or a library's that is a box.
fn owned<'f>(
    facts: &'f Facts,
    plan: &Plan,
    container: &Container,
) -> Vec<&'f super::facts::Folder> {
    use super::facts::within;
    let libraries = plan.libraries.iter().flat_map(|library| &library.owns);
    let others: Vec<&String> = (plan.containers.iter())
        .filter(|other| other.named.id != container.named.id)
        .flat_map(|other| &other.owns)
        .chain(libraries)
        .collect();
    // A file of the folder is another's when that one owns it by a path
    // at or under the folder.
    let taken = |folder: &str, file: &str| {
        others.iter().any(|own| {
            let own = dir(own);
            (own == folder || within(folder, own)) && (own == file || within(own, file))
        })
    };
    let own = |folder: &&super::facts::Folder| {
        let holds = |owned: &String| dir(owned) == folder.path || within(dir(owned), &folder.path);
        container.owns.iter().any(holds)
            && (facts.sources.iter())
                .any(|file| within(&folder.path, file) && !taken(&folder.path, file))
    };
    facts.folders.iter().filter(own).collect()
}

/// Where the source of `container` starts: the `src` of its package,
/// when `folders`, its folders, has some there.
fn root(container: &Container, folders: &[&super::facts::Folder]) -> String {
    (container.code.as_deref()).map_or_else(String::new, |code| {
        let src = super::facts::join(code, "src");
        let has = folders
            .iter()
            .any(|folder| super::facts::within(&src, &folder.path));
        if has { src } else { code.to_owned() }
    })
}

/// The folders of `container` its parts are taken from by rule.
pub(crate) fn splittable<'f>(
    facts: &'f Facts,
    plan: &Plan,
    container: &Container,
) -> Vec<&'f super::facts::Folder> {
    let folders = owned(facts, plan, container);
    bases(&folders, &root(container, &folders))
}

/// Splits each large container of `plan` into parts: as the meaning
/// groups its folders, or else one for each of its largest folders.
#[expect(
    clippy::too_many_lines,
    reason = "the checks of what the meaning says, then the parts by rule"
)]
fn parts(rules: &mut Rules<'_>, plan: &mut Plan) {
    let facts = rules.facts;
    for (id, groups) in &rules.meaning.parts {
        if plan
            .container(id)
            .is_none_or(|container| container.store.is_some())
        {
            let ids = plan
                .containers
                .iter()
                .map(|container| container.named.id.as_str());
            let path = format!("parts.{id}");
            let told = meaning::unknown(&path, id, "container's id", ids);
            rules.problems.push(Problem::whole(told));
            continue;
        }
        if !(2..=PARTS).contains(&groups.len()) {
            let told = format!(
                "`parts.{id}` has {} groups: a container has two to nine parts, or none",
                groups.len()
            );
            rules.problems.push(Problem::of(id, told));
        }
    }
    // A part's id gives way to every id made before it.
    let around = plan.around.iter().map(|around| &around.named.id);
    let around = around.chain(plan.libraries.iter().map(|library| &library.named.id));
    let containers = plan.containers.iter().map(|container| &container.named.id);
    let mut taken: BTreeSet<String> = (containers.chain(around).chain([&plan.system.id]))
        .cloned()
        .collect();
    let mut all = BTreeMap::new();
    for container in &plan.containers {
        let said = rules.meaning.parts.get(&container.named.id);
        let id = &container.named.id;
        let folders = owned(facts, plan, container);
        if container.files <= LARGE {
            if said.is_some() {
                let told = format!(
                    "`parts.{id}` splits a container that owns {} source files: only one of \
                     more than {LARGE} has parts, so take it out",
                    container.files
                );
                rules.problems.push(Problem::of(id, told));
            }
            continue;
        }
        let mut parts: Vec<Part> = Vec::new();
        let mut part = |rules: &mut Rules<'_>, at: usize, said: Option<&meaning::Group>| {
            let listed: Vec<&super::facts::Folder> = match said {
                Some(group) => (group.folders.iter())
                    .filter_map(|path| folders.iter().find(|folder| folder.path == *path))
                    .copied()
                    .collect(),
                None => vec![folders[at]],
            };
            let largest = listed
                .iter()
                .max_by_key(|folder| (folder.files, &folder.path))?;
            let folder = Some(snake(base(&largest.path))).filter(|folder| !folder.is_empty());
            let folder = folder.unwrap_or_else(|| "part".to_owned());
            let part = free(&mut taken, &format!("{id}_{folder}"), "part");
            let path = format!("parts.{id}[{at}]");
            let named = match said {
                Some(group) => rules.named(
                    &path,
                    &part,
                    "part",
                    &container.named.title,
                    group.title.as_ref(),
                    group.statement.as_ref(),
                ),
                // A part the rules made is named after its folder: what
                // it is for is the meaning's to say, and no problem
                // when it does not.
                None => Named {
                    title: titled(&folder),
                    statement: format!(
                        "The code of {} under the folder {}, which Cox made a part of it by \
                         rule and nobody has described yet.",
                        container.named.title, largest.path
                    ),
                    id: part,
                },
            };
            Some(Part {
                named,
                folders: listed.iter().map(|folder| folder.path.clone()).collect(),
            })
        };
        if let Some(groups) = said {
            let mut seen: BTreeSet<&str> = BTreeSet::new();
            for (at, group) in groups.iter().enumerate() {
                for (nth, path) in group.folders.iter().enumerate() {
                    let known = folders.iter().any(|folder| folder.path == *path);
                    let at = format!("parts.{id}[{at}].folders[{nth}]");
                    if !known {
                        let folders = folders.iter().map(|folder| folder.path.as_str());
                        let what = "folder of the container's source";
                        let told = meaning::unknown(&at, path, what, folders);
                        rules.problems.push(Problem::of(id, told));
                    } else if !seen.insert(path) {
                        let told = format!(
                            "`{at}` names \"{path}\" a second time: a folder is in one part"
                        );
                        rules.problems.push(Problem::of(id, told));
                    }
                }
                if group.folders.is_empty() {
                    let told = format!(
                        "`parts.{id}[{at}].folders` is empty: a part is one folder or more"
                    );
                    rules.problems.push(Problem::of(id, told));
                }
                parts.extend(part(rules, at, Some(group)));
            }
        } else {
            let mut based = bases(&folders, &root(container, &folders));
            based.sort_by(|one, other| {
                (other.files.cmp(&one.files)).then_with(|| one.path.cmp(&other.path))
            });
            based.truncate(PARTS);
            based.sort_by(|one, other| one.path.cmp(&other.path));
            if based.len() >= 2 {
                let at = |folder: &super::facts::Folder| {
                    folders.iter().position(|one| one.path == folder.path)
                };
                let made = based
                    .iter()
                    .filter_map(|folder| part(rules, at(folder)?, None));
                parts.extend(made);
            }
        }
        if !parts.is_empty() {
            all.insert(id.clone(), parts);
        }
    }
    plan.parts = all;
}
