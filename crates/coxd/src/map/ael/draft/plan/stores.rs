//! The stores of the system: each trace of one in the facts, with a
//! driver's trace and the infrastructure's store it reaches told as
//! one, the containers that use it, and its id.

use std::collections::{BTreeMap, BTreeSet};

use super::owns::{held, users};
use super::roles::Ruled;
use super::{Around, Container, Draft, Origin, Plan, Rules, distinct, left_out};
use crate::map::ael::draft::facts::known::{snake, words};
use crate::map::ael::draft::facts::{StoreKind, StoreSource, StoreTrace, base};
use crate::map::ael::draft::meaning::{self, Role};

/// A store, of one trace or of a driver's and the infrastructure's.
#[derive(Clone, Debug)]
pub(crate) struct Store {
    /// The keys of its traces, the infrastructure's first.
    pub keys: Vec<String>,
    pub kind: StoreKind,
    pub engine: String,
    /// What it is called where it is declared, and what its place is
    /// called.
    name: String,
    within: String,
    /// The drafts that reach it: whose code a trace of it is in, or
    /// depends on the package one is in.
    pub users: BTreeSet<usize>,
    /// The packages its driver is used in, each with the places it is
    /// used at and the drafts that reach it there.
    seen: Vec<(String, Vec<String>, BTreeSet<usize>)>,
    /// Whether the agent says it is another system's.
    pub outside: bool,
}

/// A store as it is drawn: its id, and the ids of its users.
pub(crate) struct Kept {
    pub id: String,
    pub users: Vec<String>,
}

/// The engines that are one to a driver and to the infrastructure.
fn family(engine: &str) -> &str {
    match engine {
        "postgresql" | "mysql" | "sql" | "cloud_sql" | "rds" => "sql",
        "cloud_storage" | "s3" => "objects",
        engine => engine,
    }
}

/// The words that say nothing of what a store holds.
const GENERIC: [&str; 9] = [
    "default", "this", "main", "primary", "db", "database", "bucket", "queue", "cache",
];

/// The stores of the facts, each with the drafts of `drafts` that use
/// it, and what is to be said of the traces that are no store of their
/// own.
pub(crate) fn found(
    rules: &Rules<'_>,
    chosen: &Ruled,
    drafts: &[Draft],
) -> (Vec<Store>, Vec<(String, Role, String)>) {
    let facts = rules.facts;
    let role = |trace: &StoreTrace| chosen.role(&trace.key).cloned().unwrap_or(Role::Container);
    let kept = |trace: &&StoreTrace| role(trace) != Role::LeftOut;
    let mut retold: Vec<(String, Role, String)> = Vec::new();
    let declare = |trace: &StoreTrace| match &trace.source {
        StoreSource::Infra { name, within, .. } => Some(Store {
            keys: vec![trace.key.clone()],
            kind: trace.kind,
            engine: trace.engine.clone(),
            name: name.clone(),
            within: within.clone(),
            users: BTreeSet::new(),
            seen: Vec::new(),
            outside: role(trace) == Role::Outside,
        }),
        StoreSource::Driver { .. } => None,
    };
    let mut stores: Vec<Store> = (facts.stores.iter().filter(kept))
        .filter_map(declare)
        .collect();
    let declared = stores.len();
    let drivers = facts.stores.iter().filter(kept);
    let drivers = drivers.filter_map(|trace| match &trace.source {
        StoreSource::Driver {
            package, places, ..
        } => Some((trace, package.as_str(), places)),
        StoreSource::Infra { .. } => None,
    });
    // What the code of a package that is left out reaches is no store
    // of the system.
    let (left, drivers): (Vec<_>, Vec<_>) =
        drivers.partition(|(_, package, _)| left_out(&chosen.candidates, package));
    for (trace, ..) in left {
        let why = "the package that uses the driver is left out";
        retold.push((trace.key.clone(), Role::LeftOut, why.to_owned()));
    }
    let mut merged: Vec<bool> = vec![false; declared];
    let mut alone: Vec<Store> = Vec::new();
    for (trace, package, places) in &drivers {
        // A container that has a driver of its own reaches its own
        // store, not the one of a library it uses.
        let own = |user: &usize| {
            let code = drafts[*user].code.as_deref();
            drivers.iter().any(|(other, of, _)| {
                other.kind == trace.kind
                    && family(&other.engine) == family(&trace.engine)
                    && of != package
                    && code == Some(*of)
            })
        };
        let all = users(facts, drafts, package);
        let using: BTreeSet<usize> = all.iter().filter(|user| !own(user)).copied().collect();
        let seen = ((*package).to_owned(), (*places).clone(), using.clone());
        if using.is_empty() {
            let why = if all.is_empty() {
                "no container reaches the package that uses the driver"
            } else {
                "each container that uses this library has a store of its own"
            };
            retold.push((trace.key.clone(), Role::LeftOut, why.to_owned()));
            continue;
        }
        let named = words(base(package));
        let same = |store: &Store| {
            store.kind == trace.kind && family(&store.engine) == family(&trace.engine)
        };
        let by_name = (0..declared).find(|at| same(&stores[*at]) && stores[*at].says(&named));
        let only = || {
            let mut like = (0..declared).filter(|at| same(&stores[*at]) && !merged[*at]);
            let mut others = drivers.iter().filter(|(other, ..)| {
                other.kind == trace.kind && family(&other.engine) == family(&trace.engine)
            });
            let one = like.next().filter(|_| like.next().is_none());
            one.filter(|_| others.nth(1).is_none())
        };
        if let Some(at) = by_name.or_else(only) {
            let store = &mut stores[at];
            merged[at] = true;
            store.keys.push(trace.key.clone());
            store.engine.clone_from(&trace.engine);
            // The store a driver reaches is another system's where the
            // agent says so of the driver's trace.
            store.outside |= role(trace) == Role::Outside;
            store.users.extend(using);
            store.seen.push(seen);
            let why = format!(
                "the same store as `{}`, reached through a driver",
                store.keys[0]
            );
            retold.push((trace.key.clone(), Role::PartOf(store.keys[0].clone()), why));
        } else {
            alone.push(Store {
                keys: vec![trace.key.clone()],
                kind: trace.kind,
                engine: trace.engine.clone(),
                name: base(package).to_owned(),
                within: String::new(),
                users: using,
                seen: vec![seen],
                outside: role(trace) == Role::Outside,
            });
        }
    }
    stores.extend(alone);
    (stores, retold)
}

impl Store {
    /// Whether its name, or what it is within, has the words `named`
    /// one after another.
    fn says(&self, named: &[String]) -> bool {
        [&self.name, &self.within].iter().any(|said| {
            let said = words(said);
            !named.is_empty() && said.windows(named.len()).any(|run| run == named)
        })
    }

    /// The ids it may have, the one the rules prefer first, with its
    /// users named by `user`: its one user's id and its kind, or what
    /// it holds and its kind.
    fn names(&self, user: impl Fn(usize) -> String) -> Vec<String> {
        let suffix = self.kind.suffix();
        let said = words(&self.name);
        let holds = said
            .iter()
            .rev()
            .find(|word| !GENERIC.contains(&word.as_str()));
        let holds = holds.cloned().unwrap_or_else(|| snake(&self.engine));
        let mut names = Vec::new();
        if let Some(alone) = self.users.iter().next().filter(|_| self.users.len() == 1) {
            names.push(format!("{}_{suffix}", user(*alone)));
        }
        names.push(format!("{holds}_{suffix}"));
        if !self.within.is_empty() {
            names.push(format!("{}_{holds}_{suffix}", snake(&self.within)));
        }
        names.push(format!(
            "{}_{suffix}",
            snake(&format!("{} {}", self.within, self.name))
        ));
        names.dedup();
        names
    }
}

/// Puts the stores `stores` on `plan`, each with its id, its name and
/// its place, and the stores the meaning adds; and answers each with
/// its users, for the lines to them.
#[expect(
    clippy::too_many_lines,
    reason = "one store after another, each checked against the meaning"
)]
pub(crate) fn planned(
    rules: &mut Rules<'_>,
    plan: &mut Plan,
    drafts: &[Draft],
    found: &(Vec<Store>, Vec<(String, Role, String)>),
) -> Vec<Kept> {
    let (stores, retold) = found;
    for (key, role, why) in retold {
        let candidate = plan.candidates.iter_mut().find(|one| one.key == *key);
        if let Some(candidate) = candidate.filter(|one| !one.said) {
            candidate.role = role.clone();
            candidate.why.clone_from(why);
        }
    }
    let taken = drafts.iter().map(|draft| draft.id.clone());
    let taken: BTreeSet<String> = taken.chain([plan.system.id.clone()]).collect();
    let wanted = stores
        .iter()
        .map(|store| (store.names(|user| drafts[user].id.clone()), Origin::Code));
    let ids = distinct(&wanted.collect::<Vec<_>>(), &taken);
    let system = plan.system.title.clone();
    let mut kept = Vec::new();
    let mut known: BTreeSet<&str> = BTreeSet::new();
    let container = |plan: &Plan, id: &str| {
        let mut code = plan.containers.iter().filter(|one| one.store.is_none());
        code.find(|one| one.named.id == id)
            .map(|one| one.named.id.clone())
    };
    for (store, id) in stores.iter().zip(&ids) {
        let said = rules.meaning.stores.get(id);
        known.insert(id.as_str());
        let path = format!("stores.{id}");
        let named = rules.named(
            &path,
            id,
            "store",
            &system,
            said.and_then(|said| said.title.as_ref()),
            said.and_then(|said| said.statement.as_ref()),
        );
        // The users the meaning says are the store's users, each of
        // which reaches a trace of it where the code has one. What the
        // rules found says who uses it only where one container holds
        // the trace.
        let reach: Vec<String> = (store.users.iter())
            .map(|user| drafts[*user].id.clone())
            .collect();
        let used_by = said.map_or(&[][..], |said| said.used_by.as_slice());
        let mut users: Vec<String> = Vec::new();
        for (at, user) in used_by.iter().enumerate() {
            let path = format!("{path}.used_by[{at}]");
            match container(plan, user) {
                Some(user) if store.seen.is_empty() || reach.contains(&user) => users.push(user),
                Some(user) => rules.unreached(&path, &user, id, "user", &reach),
                None => {
                    let ids = plan.containers.iter().filter(|one| one.store.is_none());
                    let ids = ids.map(|one| one.named.id.as_str());
                    let told = meaning::unknown(&path, user, "container's id", ids);
                    rules.wrong(id, told);
                }
            }
        }
        if used_by.is_empty() {
            let seen = store.seen.iter().flat_map(|(package, places, reaching)| {
                let held = held(rules.facts, plan, drafts, package, places);
                held.into_iter().map(move |holders| {
                    let ids = holders.intersection(reaching);
                    let ids = ids.map(|at| drafts[*at].id.clone());
                    (package.clone(), ids.collect())
                })
            });
            let seen: Vec<(String, Vec<String>)> = seen.collect();
            users = rules.using(&format!("{path}.used_by"), id, "use", &seen);
        }
        users.sort();
        users.dedup();
        kept.push(Kept {
            id: id.clone(),
            users,
        });
        if store.outside {
            plan.around.push(Around {
                named,
                person: false,
                icon: Some("store".to_owned()),
            });
            continue;
        }
        let place = said.and_then(|said| said.place.as_ref());
        let place = place.map_or_else(
            || (id.clone(), named.title.clone()),
            |place| (place.id.clone(), place.name.clone()),
        );
        plan.containers.push(Container {
            named,
            key: store.keys[0].clone(),
            runtime: Some(store.engine.clone()),
            icon: "store".to_owned(),
            place,
            store: Some(store.kind),
            owns: Vec::new(),
            files: 0,
            code: None,
        });
    }
    for id in rules.meaning.stores.keys() {
        if !known.contains(id.as_str()) {
            let path = format!("stores.{id}");
            let ids = ids.iter().map(String::as_str);
            let told = meaning::unknown(&path, id, "store's id", ids);
            rules.wrong("", told);
        }
    }
    let mut more: BTreeMap<(String, StoreKind), usize> = BTreeMap::new();
    for (at, added) in rules.meaning.more_stores.iter().enumerate() {
        let path = format!("more_stores[{at}]");
        let Some(of) = container(plan, &added.of) else {
            let ids = plan.containers.iter().filter(|one| one.store.is_none());
            let ids = ids.map(|one| one.named.id.as_str());
            let path = format!("{path}.of");
            let told = meaning::unknown(&path, &added.of, "container's id", ids);
            rules.wrong("", told);
            continue;
        };
        if let Some(first) = more.insert((of.clone(), added.kind), at) {
            let told = format!(
                "`{path}` is a second store of the kind `{}` of `{of}`, after \
                 `more_stores[{first}]`: a container has one store of a kind that no file \
                 tells of, so put the two together, as its \"Data folder\" is all the files \
                 it keeps",
                added.kind.suffix()
            );
            rules.wrong(&of, told);
            continue;
        }
        // A store of the kind the rules found already keeps its id.
        let wanted = format!("{of}_{}", added.kind.suffix());
        let taken = |id: &String| {
            plan.containers.iter().any(|one| one.named.id == *id) || plan.system.id == *id
        };
        let numbered = (2..).map(|nth| format!("{wanted}_{nth}"));
        let Some(id) = [wanted.clone()]
            .into_iter()
            .chain(numbered)
            .find(|id| !taken(id))
        else {
            continue;
        };
        let named = rules.named(
            &path,
            &id,
            "store",
            &system,
            added.title.as_ref(),
            added.statement.as_ref(),
        );
        let place = plan.container(&of).map(|of| of.place.clone());
        plan.containers.push(Container {
            place: place.unwrap_or_else(|| (id.clone(), named.title.clone())),
            named,
            key: path,
            runtime: Some(added.kind.word().to_owned()),
            icon: "store".to_owned(),
            store: Some(added.kind),
            owns: Vec::new(),
            files: 0,
            code: None,
        });
        kept.push(Kept {
            id,
            users: vec![of],
        });
    }
    kept
}
