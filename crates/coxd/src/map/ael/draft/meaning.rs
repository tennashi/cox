//! What the agent says of a repository that its files cannot: which
//! candidate is what where the rule's answer is wrong, who the people
//! and the systems outside are, names and statements, and which box the
//! rules left whole is split into parts. It is read from the agent's
//! JSON, which names nothing the facts do not have: what is wrong with
//! it is told in sentences the agent can act on, each naming where in
//! the JSON it is, what was given and what is accepted.

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

use super::facts::StoreKind;

/// What a candidate is on the map.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub(crate) enum Role {
    /// A box inside the system.
    Container,
    /// No box: its files are its one user's, or the system's.
    Library,
    /// A box inside each container that links it: a library with a
    /// responsibility and a structure of its own.
    SharedLibrary,
    /// No box: a helper or a mode of the container of the key.
    PartOf(String),
    /// In `ignore`.
    LeftOut,
    /// Another system's: of a store alone.
    Outside,
}

impl Role {
    /// The role as the agent writes it.
    pub fn said(&self) -> String {
        match self {
            Self::Container => "container".to_owned(),
            Self::Library => "library".to_owned(),
            Self::SharedLibrary => "shared_library".to_owned(),
            Self::PartOf(of) => format!("part_of {of}"),
            Self::LeftOut => "left_out".to_owned(),
            Self::Outside => "outside".to_owned(),
        }
    }
}

/// A name and a statement, each as far as it is said.
#[derive(Clone, Debug, Default, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct System {
    pub id: Option<String>,
    pub title: Option<String>,
    pub statement: Option<String>,
}

/// The role of the candidate `key`, and why.
#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct Said {
    pub key: String,
    pub role: Role,
    #[serde(default)]
    pub why: String,
}

/// Where a component runs.
#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct Place {
    pub id: String,
    pub name: String,
}

/// What is said of a container, by the id the rules gave it.
#[derive(Clone, Debug, Default, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct Container {
    /// Another id for it, which none takes: read to say so.
    pub id: Option<String>,
    pub title: Option<String>,
    pub statement: Option<String>,
    pub runtime: Option<String>,
    pub icon: Option<String>,
    pub place: Option<Place>,
}

/// What is said of a store.
#[derive(Clone, Debug, Default, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct Store {
    pub title: Option<String>,
    pub statement: Option<String>,
    /// The containers that use it; the one whose own code holds its
    /// trace, when not given.
    #[serde(default)]
    pub used_by: Vec<String>,
    pub place: Option<Place>,
}

/// A store no file tells of, as the files a program keeps on disk.
#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct MoreStore {
    pub of: String,
    pub kind: StoreKind,
    pub title: Option<String>,
    pub statement: Option<String>,
}

/// One end of a person's line.
#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct Uses {
    pub to: String,
    pub purpose: Option<String>,
}

/// Someone who uses the system.
#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct Person {
    pub id: String,
    pub title: Option<String>,
    pub statement: Option<String>,
    #[serde(default)]
    pub uses: Vec<Uses>,
}

/// What crosses a line between two components.
#[derive(Clone, Debug, Default, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct Interface {
    pub title: Option<String>,
    pub statement: Option<String>,
    pub mechanism: Option<String>,
    pub protocol: Option<String>,
    pub direction: Option<String>,
    pub sync: Option<String>,
    #[serde(default)]
    pub irreversible: bool,
}

/// A container at one end of a line of a system outside, with what
/// holds of that line alone.
#[derive(Clone, Debug, Default, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct End {
    pub id: String,
    pub purpose: Option<String>,
    /// Whether this exchange does what cannot be taken back.
    #[serde(default)]
    pub irreversible: bool,
    pub interface: Option<Interface>,
}

/// An end of a line as the agent writes it: a container's id alone, or
/// an object that says more of the line.
fn ends<'de, D: serde::Deserializer<'de>>(said: D) -> Result<Vec<End>, D::Error> {
    #[derive(Deserialize)]
    #[serde(untagged)]
    enum Said {
        Id(String),
        End(serde_json::Value),
    }
    let said = Vec::<Said>::deserialize(said)?;
    let end = |said| match said {
        Said::Id(id) => Ok(End {
            id,
            ..End::default()
        }),
        Said::End(end) => End::deserialize(end).map_err(|error| {
            serde::de::Error::custom(format!(
                "an entry of `from` or `to` is a container's id, or an object {{ \"id\", \
                 \"purpose\", \"irreversible\", \"interface\" }}: {error}"
            ))
        }),
    };
    said.into_iter().map(end).collect()
}

/// The ends of `from`, which may be left out.
fn ends_said<'de, D: serde::Deserializer<'de>>(said: D) -> Result<Option<Vec<End>>, D::Error> {
    #[derive(Deserialize)]
    struct Given(#[serde(deserialize_with = "ends")] Vec<End>);
    let given = Option::<Given>::deserialize(said)?;
    Ok(given.map(|Given(ends)| ends))
}

/// A system outside ours.
#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct Outside {
    /// Its id: that of its one candidate, when not given.
    pub id: Option<String>,
    /// The candidates of the facts that are this system, by their keys.
    #[serde(default)]
    pub of: Vec<String>,
    pub title: Option<String>,
    pub statement: Option<String>,
    pub icon: Option<String>,
    /// The containers that call it; those the traces say, when not
    /// given.
    #[serde(default, deserialize_with = "ends_said")]
    pub from: Option<Vec<End>>,
    /// The containers it calls.
    #[serde(default, deserialize_with = "ends")]
    pub to: Vec<End>,
    /// What holds of each of its lines that says nothing of its own.
    pub purpose: Option<String>,
    pub interface: Option<Interface>,
}

impl Outside {
    /// The id it is drawn with where no other is taken: that of its
    /// one candidate, or the one it is given.
    pub fn about(&self) -> String {
        let of = |key: &String| key.trim_start_matches("outside:").to_owned();
        match (self.of.as_slice(), &self.id) {
            ([alone], _) => of(alone),
            (_, Some(id)) => id.clone(),
            (several, None) => several.first().map_or_else(String::new, of),
        }
    }
}

/// A line between two components, with where the code makes it.
#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct Line {
    pub from: String,
    pub to: String,
    pub purpose: Option<String>,
    /// `path` or `path:line`.
    pub evidence: Option<String>,
    pub interface: Option<Interface>,
}

/// A line between two parts, or from a part to a library that is a
/// box, that the scan of the imports did not see, with where the code
/// makes it.
#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct Use {
    pub from: String,
    pub to: String,
    pub purpose: Option<String>,
    /// `path` or `path:line`.
    pub evidence: Option<String>,
}

/// What is said of a part, by the id the rules gave it.
#[derive(Clone, Debug, Default, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct Part {
    pub title: Option<String>,
    pub statement: Option<String>,
}

/// What the agent says of a repository.
#[derive(Clone, Debug, Default, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct Meaning {
    #[serde(default)]
    pub system: System,
    #[serde(default)]
    pub roles: Vec<Said>,
    #[serde(default)]
    pub containers: BTreeMap<String, Container>,
    /// What is said of each library that is a box, by the id the rules
    /// gave it.
    #[serde(default)]
    pub libraries: BTreeMap<String, System>,
    #[serde(default)]
    pub stores: BTreeMap<String, Store>,
    #[serde(default)]
    pub more_stores: Vec<MoreStore>,
    #[serde(default)]
    pub people: Vec<Person>,
    #[serde(default)]
    pub outside: Vec<Outside>,
    #[serde(default)]
    pub lines: Vec<Line>,
    #[serde(default)]
    pub parts: BTreeMap<String, Part>,
    /// The boxes the rules left whole that are split into a part for
    /// each of their modules, by their ids: a container, a library that
    /// is a box, or a part.
    #[serde(default)]
    pub split: Vec<String>,
    #[serde(default)]
    pub uses: Vec<Use>,
}

/// Something wrong with a meaning, as a sentence the agent can act on.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub(crate) struct Problem {
    /// The id of the box it is about: none for what is about the
    /// meaning as a whole.
    pub about: Option<String>,
    pub told: String,
}

impl Problem {
    /// A problem of the meaning as a whole.
    pub(crate) fn whole(told: String) -> Self {
        Self { about: None, told }
    }

    /// A problem of the box `about`, or of the meaning as a whole when
    /// that is empty.
    pub(crate) fn of(about: &str, told: String) -> Self {
        Self {
            about: (!about.is_empty()).then(|| about.to_owned()),
            told,
        }
    }
}

/// The icons a component is drawn with.
pub(crate) const ICONS: [&str; 27] = [
    "person", "phone", "agent", "folder", "globe", "android", "apps", "run", "download", "gear",
    "box", "window", "layers", "cycle", "plug", "store", "braces", "terminal", "branch", "net",
    "search", "doc", "server", "clock", "chat", "check", "socket",
];

/// The icon of a store, which no other container takes.
pub(crate) const STORE: &str = "store";

/// What an interface's mechanism, direction and synchrony may be.
pub(crate) const MECHANISMS: [&str; 5] = ["api", "wire", "format", "plugin", "stream"];
pub(crate) const DIRECTIONS: [&str; 2] = ["one_way", "both"];
pub(crate) const SYNCS: [&str; 2] = ["sync", "async"];

impl Meaning {
    /// The meaning the JSON `said` says.
    ///
    /// # Errors
    ///
    /// Where it does not read as one.
    pub fn parse(said: &serde_json::Value) -> Result<Self, Problem> {
        Self::deserialize(said).map_err(|error| {
            Problem::whole(format!(
                "the meaning does not read: {error}. Its form is told by draft_map with no \
                 meaning."
            ))
        })
    }

    /// What is wrong with the containers that are given the icon of a
    /// store.
    fn programs_as_stores(&self) -> Vec<Problem> {
        let given = self.containers.iter();
        let given = given.filter(|(_, container)| container.icon.as_deref() == Some(STORE));
        let told = |(id, _): (&String, _)| {
            let told = format!(
                "`containers.{id}.icon` is \"{STORE}\": that icon is a store's alone, a \
                 database, a bucket, a queue, a cache or a data folder. A program takes one \
                 that says how it runs, as server, window, terminal, phone, gear or clock"
            );
            Problem::of(id, told)
        };
        given.map(told).collect()
    }

    /// What is wrong with its words alone, whatever the repository: an
    /// icon, a mechanism, a direction or a synchrony that is none, an
    /// id that is not `snake_case`, a role with no reason.
    pub fn words(&self) -> Vec<Problem> {
        let mut problems = Vec::new();
        let mut among = |about: &str, path: String, given: Option<&String>, accepted: &[&str]| {
            if let Some(given) = given.filter(|given| !accepted.contains(&given.as_str())) {
                let told = format!(
                    "`{path}` is \"{given}\": it is one of {}",
                    accepted.join(", ")
                );
                problems.push(Problem::of(about, told));
            }
        };
        let mut crossing = |about: &str, path: &str, interface: Option<&Interface>| {
            if let Some(interface) = interface {
                let fields = [
                    ("mechanism", &interface.mechanism, &MECHANISMS[..]),
                    ("direction", &interface.direction, &DIRECTIONS[..]),
                    ("sync", &interface.sync, &SYNCS[..]),
                ];
                for (field, given, accepted) in fields {
                    let path = format!("{path}.interface.{field}");
                    among(about, path, given.as_ref(), accepted);
                }
            }
        };
        for (at, outside) in self.outside.iter().enumerate() {
            let about = outside.about();
            let path = format!("outside[{at}]");
            crossing(&about, &path, outside.interface.as_ref());
            let from = outside.from.iter().flatten().enumerate();
            let from = from.map(|(nth, end)| (format!("{path}.from[{nth}]"), end));
            let to = outside.to.iter().enumerate();
            let to = to.map(|(nth, end)| (format!("{path}.to[{nth}]"), end));
            for (path, end) in from.chain(to) {
                crossing(&about, &path, end.interface.as_ref());
            }
        }
        for (at, line) in self.lines.iter().enumerate() {
            let path = format!("lines[{at}]");
            crossing(&line.from, &path, line.interface.as_ref());
        }
        for (id, container) in &self.containers {
            let path = format!("containers.{id}.icon");
            among(id, path, container.icon.as_ref(), &ICONS);
        }
        for (at, outside) in self.outside.iter().enumerate() {
            let path = format!("outside[{at}].icon");
            among(&outside.about(), path, outside.icon.as_ref(), &ICONS);
        }
        problems.extend(self.programs_as_stores());
        let mut ids: Vec<(String, &str)> = Vec::new();
        ids.extend(
            self.system
                .id
                .iter()
                .map(|id| ("system.id".to_owned(), id.as_str())),
        );
        for (id, container) in &self.containers {
            if container.id.is_some() {
                let told = format!(
                    "`containers.{id}.id` is given: a container's id is made by rule, the \
                     same whoever draws the map, and is not the meaning's to change. Its \
                     `title` is what a reader sees, so say its name there, and take the `id` \
                     out"
                );
                problems.push(Problem::of(id, told));
            }
            let place = container.place.iter();
            ids.extend(place.map(|place| (format!("containers.{id}.place.id"), place.id.as_str())));
        }
        for (id, store) in &self.stores {
            let place = store.place.iter();
            ids.extend(place.map(|place| (format!("stores.{id}.place.id"), place.id.as_str())));
        }
        let people = self.people.iter().enumerate();
        ids.extend(people.map(|(at, person)| (format!("people[{at}].id"), person.id.as_str())));
        let outside = self.outside.iter().enumerate();
        ids.extend(outside.filter_map(|(at, outside)| {
            Some((format!("outside[{at}].id"), outside.id.as_deref()?))
        }));
        for (path, id) in ids {
            if !is_id(id) {
                problems.push(Problem::whole(format!(
                    "`{path}` is \"{id}\": an id is snake_case, small letters, digits and `_`, \
                     starting with a letter, as \"{}\"",
                    super::facts::known::snake(id)
                )));
            }
        }
        for (at, said) in self.roles.iter().enumerate() {
            if said.why.trim().is_empty() {
                problems.push(Problem::whole(format!(
                    "`roles[{at}].why` is missing: say in a few words why `{}` is {}, from \
                     what you read in the repository",
                    said.key,
                    said.role.said()
                )));
            }
        }
        problems
    }
}

/// Whether `id` is `snake_case`, starting with a letter.
pub(crate) fn is_id(id: &str) -> bool {
    let snake = |c: char| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '_';
    id.starts_with(|c: char| c.is_ascii_lowercase()) && id.chars().all(snake)
}

/// How many of the nearest names a problem lists.
const NEAREST: usize = 6;

/// The names of `known` nearest to `given`, a few: those that hold it
/// or that it holds first, then those that share the most with it.
pub(crate) fn nearest<'k>(given: &str, known: impl IntoIterator<Item = &'k str>) -> Vec<&'k str> {
    let shared = |name: &str| {
        let start = name.chars().zip(given.chars());
        let start = start.take_while(|(one, other)| one == other).count();
        let holds = name.contains(given) || given.contains(name);
        let last = |path: &str| path.rsplit(['/', '#', '.', '_']).next().map(str::to_owned);
        (holds, last(name) == last(given), start)
    };
    let mut known: Vec<&str> = known.into_iter().collect();
    known.sort_by(|one, other| shared(other).cmp(&shared(one)).then(one.cmp(other)));
    known.truncate(NEAREST);
    known
}

/// The problem that `path` of the meaning names `given`, which is none
/// of `known`, the `what` there are.
pub(crate) fn unknown<'k>(
    path: &str,
    given: &str,
    what: &str,
    known: impl IntoIterator<Item = &'k str>,
) -> String {
    let nearest = nearest(given, known);
    if nearest.is_empty() {
        return format!("`{path}` names \"{given}\", and there is no {what} at all");
    }
    format!(
        "`{path}` names \"{given}\", which is no {what}. The nearest are: {}",
        nearest.join(", ")
    )
}
