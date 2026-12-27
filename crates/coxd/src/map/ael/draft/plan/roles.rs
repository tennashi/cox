//! What each candidate is: a container, a library, which is a box of
//! its own only where the agent says so, a part of another, or left
//! out. The rules give each a role and say why; the agent
//! changes one by naming the candidate's key. Then the containers that
//! run code are drafted, each with the ids it may have.

use std::collections::{BTreeMap, BTreeSet};

use super::{Candidate, CandidateKind, Draft, Origin, Rules};
use crate::map::ael::draft::facts::known::{Started, Tool, snake, tool, words};
use crate::map::ael::draft::facts::{
    Deployment, DeploymentKind, Ecosystem, Facts, Hint, OutsideKind, OutsideTrace, Program,
    ProgramKind, base, folder, key_of, within,
};
use crate::map::ael::draft::meaning::{self, Role};

/// The candidates, each with its role.
pub(crate) struct Ruled {
    pub candidates: Vec<Candidate>,
    /// The deployments that are a container each, by the key of the
    /// program they run.
    pub split: BTreeMap<String, Vec<String>>,
}

impl Ruled {
    /// The candidate with the key `key`.
    pub fn candidate(&self, key: &str) -> Option<&Candidate> {
        self.candidates
            .iter()
            .find(|candidate| candidate.key == key)
    }

    /// The role of the candidate `key`.
    pub fn role(&self, key: &str) -> Option<&Role> {
        self.candidate(key).map(|candidate| &candidate.role)
    }
}

/// The reasons to leave out the program `program`: its own, and those
/// of its package.
fn hints(facts: &Facts, program: &Program) -> Vec<Hint> {
    let package = facts.package(&program.package);
    let of_package = package.into_iter().flat_map(|package| package.hints.iter());
    let mut hints: Vec<Hint> = program.hints.iter().chain(of_package).copied().collect();
    hints.sort_unstable();
    hints.dedup();
    hints
}

/// Whether the deployment `deployment` is kept running, or run for a
/// job of its own, where the system is deployed.
fn stands(deployment: &Deployment) -> bool {
    let kind = matches!(
        deployment.kind,
        DeploymentKind::Service | DeploymentKind::Job
    );
    kind && !deployment.development && !deployment.prepares
}

/// Which of the deployments `keys`, the containers one program is run
/// as, the job `job` prepares, which is run once at each deployment,
/// and why that one: the one whose name the job's carries, the longest
/// of them, or else the one whose name starts most as the job's does,
/// the first of those by its key.
fn prepared(facts: &Facts, job: &Deployment, keys: &[String]) -> Option<(String, String)> {
    let named = words(&job.name);
    let others = keys.iter().filter_map(|key| {
        let other = facts.deployments.iter().find(|one| one.key == *key)?;
        Some((other, words(&other.name)))
    });
    let others: Vec<(&Deployment, Vec<String>)> = others.collect();
    let carried = others.iter().filter(|(_, name)| {
        !name.is_empty() && named.windows(name.len()).any(|run| run == name.as_slice())
    });
    if let Some((other, _)) = carried.max_by_key(|(other, name)| (name.len(), &other.key)) {
        let why = format!(
            "run once at each deployment to prepare another, as a migration does, and its \
             name carries that of `{}`",
            other.name
        );
        return Some((other.key.clone(), why));
    }
    let shared = |name: &[String]| {
        let both = name.iter().zip(&named);
        both.take_while(|(one, other)| one == other).count()
    };
    let nearest = others
        .iter()
        .min_by_key(|(other, name)| (std::cmp::Reverse(shared(name)), other.key.as_str()));
    nearest.map(|(other, _)| {
        let why = format!(
            "run once at each deployment to prepare another, as a migration does: neither \
             its name nor a store says which, so it is of `{}`, whose name is the nearest \
             of those run from the same image. Say another in `roles` if it prepares that one",
            other.name
        );
        (other.key.clone(), why)
    })
}

/// What the agent says the candidates are, by their keys: each a key of
/// the facts, or a folder or file of the repository, with a role one of
/// its kind may have.
fn said(
    rules: &mut Rules<'_>,
    kinds: &BTreeMap<String, CandidateKind>,
) -> BTreeMap<String, (Role, String, CandidateKind)> {
    let facts = rules.facts;
    let mut said: BTreeMap<String, (Role, String, CandidateKind)> = BTreeMap::new();
    for (at, one) in rules.meaning.roles.iter().enumerate() {
        let key = one.key.trim_end_matches('/');
        let key = if key.is_empty() { "." } else { key };
        let tracked = facts
            .files
            .iter()
            .any(|file| file == key || within(key, file));
        let file = facts.files.iter().any(|file| file == key);
        let kind = match kinds.get(key) {
            Some(kind) => *kind,
            None if file && one.role == Role::Container => {
                let told = format!(
                    "`roles[{at}].key` is the file `{key}`, and a container is a candidate \
                     or a folder: name the folder that holds what runs, as `{}`",
                    folder(key)
                );
                rules.wrong("", told);
                continue;
            }
            None if tracked => CandidateKind::Folder,
            None => {
                let keys = kinds.keys().map(String::as_str);
                let path = format!("roles[{at}].key");
                let what = "candidate's key, and no folder or file of the repository";
                let told = meaning::unknown(&path, &one.key, what, keys);
                rules.wrong("", told);
                continue;
            }
        };
        let accepted: &[&str] = match kind {
            CandidateKind::Store => &["container", "left_out", "outside"],
            CandidateKind::Deployment => &["container", "part_of", "left_out"],
            CandidateKind::Outside => &["outside", "left_out"],
            CandidateKind::Package => &[
                "container",
                "library",
                "shared_library",
                "part_of",
                "left_out",
            ],
            _ => &["container", "library", "part_of", "left_out"],
        };
        let given = match &one.role {
            Role::PartOf(_) => "part_of".to_owned(),
            role => role.said(),
        };
        if !accepted.contains(&given.as_str()) {
            let told = format!(
                "`roles[{at}].role` is \"{given}\" for `{key}`: it is one of {}",
                accepted.join(", ")
            );
            rules.wrong("", told);
            continue;
        }
        if said.contains_key(key) {
            let told =
                format!("`roles[{at}].key` names `{key}` a second time: a candidate has one role");
            rules.wrong("", told);
            continue;
        }
        said.insert(key.to_owned(), (one.role.clone(), one.why.clone(), kind));
    }
    said
}

/// The role of each candidate of the facts: what the agent says, or
/// what the rules give it.
#[expect(clippy::too_many_lines, reason = "one rule after another")]
pub(crate) fn ruled(rules: &mut Rules<'_>) -> Ruled {
    let facts = rules.facts;
    let mut kinds: BTreeMap<String, CandidateKind> = BTreeMap::new();
    for loose in &facts.loose {
        kinds.insert(loose.path.clone(), CandidateKind::Loose);
    }
    for package in &facts.packages {
        kinds.insert(key_of(&package.dir), CandidateKind::Package);
    }
    for program in &facts.programs {
        kinds.insert(program.key.clone(), CandidateKind::Program);
    }
    for deployment in &facts.deployments {
        kinds.insert(deployment.key.clone(), CandidateKind::Deployment);
    }
    for store in &facts.stores {
        kinds.insert(store.key.clone(), CandidateKind::Store);
    }
    for outsider in &facts.outsiders {
        kinds.insert(outsider.key.clone(), CandidateKind::Outside);
    }
    let said = said(rules, &kinds);
    let told = |key: &str| {
        said.get(key)
            .map(|(role, why, _)| (role.clone(), why.clone()))
    };
    let mut candidates: Vec<Candidate> = Vec::new();
    let mut put = |key: &str, kind, what: String, given: (Role, String)| -> Role {
        let (role, why, said) = match told(key) {
            Some((role, why)) => (role, why, true),
            None => (given.0, given.1, false),
        };
        candidates.push(Candidate {
            key: key.to_owned(),
            kind,
            what,
            role: role.clone(),
            why,
            said,
        });
        role
    };

    let mut split: BTreeMap<String, Vec<String>> = BTreeMap::new();
    let mut programs: BTreeMap<&str, Role> = BTreeMap::new();
    let mut packaged: BTreeMap<String, Role> = BTreeMap::new();
    for program in &facts.programs {
        let own = facts.deployments.iter();
        let own = own.filter(|one| one.program.as_deref() == Some(program.key.as_str()));
        let standing: Vec<&Deployment> = own
            .filter(|one| match told(&one.key) {
                Some((role, _)) => role == Role::Container,
                None => stands(one),
            })
            .collect();
        let hints = hints(facts, program);
        let given = if let Some(hint) = hints.first() {
            (Role::LeftOut, hint.why().to_owned())
        } else if standing.len() >= 2 {
            let names: Vec<&str> = standing.iter().map(|one| one.name.as_str()).collect();
            let why = format!(
                "it is run as {}, each a container, so its code is the system's",
                names.join(", ")
            );
            (Role::Library, why)
        } else if program.served && !program.installed && standing.is_empty() {
            let package = key_of(&program.package);
            let why = format!(
                "a page with its scripts that `{package}` serves, and nothing shows that a \
                 browser outside the program loads it: it is a `container` when one does"
            );
            (Role::PartOf(package), why)
        } else {
            let why = match standing.first() {
                Some(one) => format!("it can be started, and is deployed as {}", one.name),
                None if program.served => format!(
                    "a page with its scripts that `{}` serves, and its web app manifest says \
                     it is installed and loaded as an app of its own",
                    key_of(&program.package)
                ),
                None => "it can be started".to_owned(),
            };
            (Role::Container, why)
        };
        let kind = match program.kind {
            ProgramKind::Server => "a server",
            ProgramKind::BrowserApp => "a browser app",
            ProgramKind::Cli => "a command",
            ProgramKind::Unknown => "a program",
        };
        let what = format!("{kind} `{}`, starting at {}", program.name, program.entry);
        let role = put(&program.key, CandidateKind::Program, what, given);
        if role == Role::Library && standing.len() >= 2 {
            let keys = standing.iter().map(|one| one.key.clone());
            split.insert(program.key.clone(), keys.collect());
        }
        programs.insert(program.key.as_str(), role);
    }

    for package in &facts.packages {
        let key = key_of(&package.dir);
        if programs.contains_key(key.as_str()) {
            continue;
        }
        let given = package.hints.first().map_or_else(
            || {
                let why = "nothing starts it: other code imports it";
                (Role::Library, why.to_owned())
            },
            |hint| (Role::LeftOut, hint.why().to_owned()),
        );
        let ecosystem = match package.ecosystem {
            Ecosystem::Cargo => "a crate",
            Ecosystem::Go => "a Go module",
            Ecosystem::Node => "a package",
        };
        let what = format!("{ecosystem} `{}`", package.name);
        let role = put(&key, CandidateKind::Package, what, given);
        packaged.insert(key, role);
    }

    for deployment in &facts.deployments {
        let program = deployment.program.as_deref();
        let role = program.and_then(|program| programs.get(program));
        let siblings = program.and_then(|program| split.get(program));
        let given = if deployment.development {
            let why = "it runs on a developer's machine, or in the tests";
            (Role::LeftOut, why.to_owned())
        } else if let (Some(program), Some(role)) = (program, role) {
            let key = program.to_owned();
            if *role == Role::LeftOut {
                (Role::LeftOut, format!("its program, `{key}`, is left out"))
            } else if siblings.is_some_and(|keys| keys.contains(&deployment.key)) {
                let why = format!("one of the deployments `{key}` is run as");
                (Role::Container, why)
            } else if let Some(started) = &deployment.starts {
                let job = facts.deployments.iter().find(|one| one.key == *started);
                let one = siblings.is_some_and(|keys| keys.contains(started));
                let of = if one { started.clone() } else { key };
                let name = job.map_or("a job", |job| job.name.as_str());
                (Role::PartOf(of), format!("the schedule that starts {name}"))
            } else if deployment.prepares {
                if let Some((of, why)) = siblings.and_then(|keys| prepared(facts, deployment, keys))
                {
                    (Role::PartOf(of), why)
                } else {
                    let why = "its name says it only prepares another, as a migration does";
                    (Role::PartOf(key), why.to_owned())
                }
            } else {
                (
                    Role::PartOf(key.clone()),
                    format!("how `{key}` is built or run"),
                )
            }
        } else if deployment.kind == DeploymentKind::Scheduled {
            let why = "a schedule that calls an address: where it starts a container, the \
                       scheduler is a system outside that calls it";
            (Role::LeftOut, why.to_owned())
        } else {
            let why = "no program of this repository is seen to run in it";
            (Role::LeftOut, why.to_owned())
        };
        let kind = match deployment.kind {
            DeploymentKind::Service => "a service",
            DeploymentKind::Job => "a job",
            DeploymentKind::Scheduled => "a schedule",
            DeploymentKind::Image => "an image",
            DeploymentKind::ComposeService => "a compose service",
        };
        let args = if deployment.args.is_empty() {
            String::new()
        } else {
            format!(", run with `{}`", deployment.args.join(" "))
        };
        let what = format!("{kind} `{}`{args}", deployment.name);
        put(&deployment.key, CandidateKind::Deployment, what, given);
    }

    for store in &facts.stores {
        let what = format!("a {} of {}", store.kind.word(), store.engine);
        let why = "a store the system is given, or reaches through a driver";
        let given = (Role::Container, why.to_owned());
        put(&store.key, CandidateKind::Store, what, given);
    }

    // What the code of a package that is left out says is no trace.
    let left = |dir: &String| {
        let key = key_of(dir);
        let role = programs.get(key.as_str()).or(packaged.get(&key));
        role == Some(&Role::LeftOut)
    };
    for outsider in &facts.outsiders {
        let traces = facts.outside.iter().filter(|trace| trace.of == outsider.id);
        let traces: Vec<&OutsideTrace> = traces.collect();
        let said = |trace: &&&OutsideTrace| {
            trace.code && (trace.packages.is_empty() || !trace.coded.iter().all(left))
        };
        let has = |kind| traces.iter().filter(said).any(|trace| trace.kind == kind);
        // The programs of it the code starts, as Cox knows them.
        let started = traces.iter().filter(said);
        let started = started.filter(|trace| trace.kind == OutsideKind::Program);
        let started: Vec<(&str, Option<Tool>)> = started
            .map(|trace| (trace.value.as_str(), tool(&trace.value)))
            .collect();
        let needed = started.iter().find_map(|(name, tool)| {
            let tool = tool.filter(|tool| tool.started != Started::Under)?;
            Some(format!(
                "the code starts `{name}`, {}, another product's that the system needs at \
                 run time",
                tool.what
            ))
        });
        let given = if has(OutsideKind::Sdk) {
            (
                Role::Outside,
                "a package depends on a client of it".to_owned(),
            )
        } else if has(OutsideKind::Infra) {
            let why = "the infrastructure declares a resource of it";
            (Role::Outside, why.to_owned())
        } else if has(OutsideKind::Host) {
            let why = "the code names a host of it in a string";
            (Role::Outside, why.to_owned())
        } else if let Some(why) = needed {
            (Role::Outside, why)
        } else if let Some((name, tool)) = started.first() {
            let why = tool.map_or_else(
                || {
                    format!(
                        "the code starts `{name}`; say `outside` if it is another product's \
                         the system needs at run time"
                    )
                },
                |tool| format!("the code starts `{name}`, {}", tool.what),
            );
            (Role::LeftOut, why)
        } else if outsider.code {
            let why = "only code that is left out says it";
            (Role::LeftOut, why.to_owned())
        } else {
            let why = "only comments, documents, tests or a developer's tools name its hosts";
            (Role::LeftOut, why.to_owned())
        };
        let programs = traces.iter();
        let programs = programs.filter(|trace| trace.kind == OutsideKind::Program);
        let what = if programs.count() == traces.len() {
            "a program the code starts".to_owned()
        } else if traces.len() == 1 {
            "a system outside, by one trace".to_owned()
        } else {
            format!("a system outside, by {} traces", traces.len())
        };
        put(&outsider.key, CandidateKind::Outside, what, given);
    }

    for loose in &facts.loose {
        let why = match loose.hints.first() {
            Some(hint) => format!("no package holds it, and {}", hint.why()),
            None => "no package holds it".to_owned(),
        };
        let what = format!("{} source files in no package", loose.files);
        put(
            &loose.path,
            CandidateKind::Loose,
            what,
            (Role::LeftOut, why),
        );
    }

    for (key, (role, why, kind)) in &said {
        if *kind == CandidateKind::Folder {
            let what = "a folder or a file the agent named".to_owned();
            put(
                key,
                CandidateKind::Folder,
                what,
                (role.clone(), why.clone()),
            );
        }
    }
    candidates.sort_by(|one, other| one.key.cmp(&other.key));

    let containers: BTreeSet<String> = (candidates.iter())
        .filter(|one| one.role == Role::Container && one.kind != CandidateKind::Store)
        .map(|one| one.key.clone())
        .collect();
    for (at, one) in rules.meaning.roles.iter().enumerate() {
        if let Role::PartOf(of) = &one.role
            && !containers.contains(of.trim_end_matches('/'))
        {
            let path = format!("roles[{at}].role.part_of");
            let keys = containers.iter().map(String::as_str);
            let what = "key of a candidate that is a container";
            let told = meaning::unknown(&path, of, what, keys);
            rules.wrong("", told);
        }
    }
    Ruled { candidates, split }
}

/// The words of `name` after those of the system `system`, when it
/// starts with them and says more.
fn after(system: &str, name: &str) -> Vec<String> {
    let name = words(name);
    let system = words(system);
    if name.len() > system.len() && name.starts_with(&system) {
        name[system.len()..].to_vec()
    } else {
        name
    }
}

/// The ids `preferred` in order, each once, and none empty.
fn names(preferred: Vec<String>) -> Vec<String> {
    let mut names: Vec<String> = Vec::new();
    for name in preferred {
        if !name.is_empty() && !names.contains(&name) {
            names.push(name);
        }
    }
    if names.is_empty() {
        names.push("container".to_owned());
    }
    names
}

/// The ids code named `name` may have as a container of the system
/// `system`, the one the rules prefer first and `more` last: its name
/// without the system's before it, or, named as the system is, the
/// system's app.
fn named(system: &str, name: &str, more: Option<String>) -> Vec<String> {
    let own = snake(name);
    let first = if own == system {
        format!("{own}_app")
    } else {
        after(system, name).join("_")
    };
    names([first, own].into_iter().chain(more).collect())
}

/// How the code of a package built by `ecosystem` runs, as a program
/// of `kind`.
fn runtime(ecosystem: Option<Ecosystem>, kind: ProgramKind) -> Option<String> {
    let runtime = match (ecosystem?, kind) {
        (_, ProgramKind::BrowserApp) => "browser_app",
        (Ecosystem::Cargo, _) => "rust",
        (Ecosystem::Go, _) => "go",
        (Ecosystem::Node, ProgramKind::Server) => "node_http_server",
        (Ecosystem::Node, _) => "node",
    };
    Some(runtime.to_owned())
}

/// The containers that run code, of the candidates `ruled` makes
/// containers, each with the ids it may have in the system `system`.
#[expect(clippy::too_many_lines, reason = "one kind of candidate after another")]
pub(crate) fn drafts(rules: &mut Rules<'_>, chosen: &Ruled, system: &str) -> Vec<Draft> {
    let facts = rules.facts;
    let ecosystem = |dir: &str| facts.package(dir).map(|package| package.ecosystem);
    let mut drafts = Vec::new();
    let containers = chosen.candidates.iter();
    for candidate in containers.filter(|candidate| candidate.role == Role::Container) {
        let key = candidate.key.as_str();
        let draft = |names: Vec<String>, origin, code: Option<String>, runtime, icon| Draft {
            key: key.to_owned(),
            origin,
            names,
            id: String::new(),
            code,
            runtime,
            icon,
        };
        match candidate.kind {
            CandidateKind::Program => {
                let Some(program) = facts.programs.iter().find(|one| one.key == key) else {
                    continue;
                };
                let beside = base(folder(&program.entry));
                let beside = snake(&format!("{beside}_{}", program.name));
                let names = named(system, &program.name, Some(beside));
                let icon = match program.kind {
                    ProgramKind::Server => "server",
                    ProgramKind::BrowserApp => "window",
                    ProgramKind::Cli => "terminal",
                    ProgramKind::Unknown => "box",
                };
                let runtime = runtime(ecosystem(&program.package), program.kind);
                // A page runs in a browser, on none of what its
                // package depends on.
                let code = (!program.served).then(|| program.package.clone());
                drafts.push(draft(names, Origin::Code, code, runtime, icon));
            }
            CandidateKind::Deployment => {
                let Some(deployment) = facts.deployments.iter().find(|one| one.key == key) else {
                    continue;
                };
                let program = deployment.program.as_ref();
                let program =
                    program.and_then(|key| facts.programs.iter().find(|one| one.key == *key));
                // The deployments of one program are named by what
                // their names say after what they all start with.
                let siblings = program.and_then(|program| chosen.split.get(&program.key));
                let others: Vec<Vec<String>> = (siblings.into_iter().flatten())
                    .filter_map(|key| facts.deployments.iter().find(|one| one.key == *key))
                    .map(|one| after(system, &one.name))
                    .collect();
                let own = after(system, &deployment.name);
                let shared = (0..own.len().saturating_sub(1))
                    .take_while(|at| {
                        others.len() > 1
                            && (others.iter())
                                .all(|other| other.len() > at + 1 && other.get(*at) == own.get(*at))
                    })
                    .count();
                let names = names(vec![own[shared..].join("_"), snake(&deployment.name)]);
                let scheduled = facts.deployments.iter().any(|one| {
                    one.kind == DeploymentKind::Scheduled
                        && one.starts.as_deref() == Some(deployment.key.as_str())
                });
                let icon = match deployment.kind {
                    DeploymentKind::Job if scheduled => "clock",
                    DeploymentKind::Job => "run",
                    _ => "server",
                };
                let code = program.map(|program| program.package.clone());
                let runtime =
                    program.and_then(|program| runtime(ecosystem(&program.package), program.kind));
                drafts.push(draft(names, Origin::Deployment, code, runtime, icon));
            }
            CandidateKind::Package => {
                let dir = if key == "." { "" } else { key };
                let name = facts.package(dir).map_or(key, |package| {
                    if dir.is_empty() {
                        package.name.as_str()
                    } else {
                        base(dir)
                    }
                });
                let names = named(system, name, None);
                let runtime = runtime(ecosystem(dir), ProgramKind::Unknown);
                drafts.push(draft(
                    names,
                    Origin::Code,
                    Some(dir.to_owned()),
                    runtime,
                    "box",
                ));
            }
            CandidateKind::Folder | CandidateKind::Loose => {
                let name = base(key);
                let name = name.split_once('.').map_or(name, |(stem, _)| stem);
                let names = named(system, name, None);
                let holder = facts.holder(&format!("{key}/x"));
                let code = holder.map(|package| package.dir.clone());
                let runtime = holder
                    .and_then(|package| runtime(Some(package.ecosystem), ProgramKind::Unknown));
                drafts.push(draft(names, Origin::Code, code, runtime, "box"));
            }
            CandidateKind::Store | CandidateKind::Outside => {}
        }
    }
    drafts
}
