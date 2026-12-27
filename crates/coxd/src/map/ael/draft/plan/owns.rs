//! Who owns which files: each folder or file a candidate stands for is
//! claimed by its container, by the system, or left out, so that every
//! source file `ael` reads has one owner or is ignored, and every claim
//! holds a file. A file two claims hold is of the longer one, as `ael`
//! gives a file to the glob that says the most of its path.

use std::collections::BTreeSet;

use super::roles::Ruled;
use super::{CandidateKind, Draft, Plan, Rules};
use crate::map::ael::draft::facts::{Facts, join, web, within};
use crate::map::ael::draft::meaning::Role;

/// The folders of the package in `dir` and of every package it depends
/// on, through others too.
pub(crate) fn reach(facts: &Facts, dir: &str) -> BTreeSet<String> {
    let mut reached = BTreeSet::from([dir.to_owned()]);
    let mut next = vec![dir.to_owned()];
    while let Some(at) = next.pop() {
        let Some(package) = facts.package(&at) else {
            continue;
        };
        for on in &package.depends_on {
            if reached.insert(on.clone()) {
                next.push(on.clone());
            }
        }
    }
    reached
}

/// Which of `drafts` use the package in `dir`: those whose code is in
/// it, or in a package that depends on it.
pub(crate) fn users(facts: &Facts, drafts: &[Draft], dir: &str) -> BTreeSet<usize> {
    let reaches = |draft: &Draft| {
        let code = draft.code.as_deref();
        code.is_some_and(|code| reach(facts, code).contains(dir))
    };
    let users = drafts.iter().enumerate();
    users
        .filter(|(_, draft)| reaches(draft))
        .map(|(at, _)| at)
        .collect()
}

/// Which of `drafts`, the containers of `plan` in their order, the code
/// at `at` is, a file or a folder of the package in `dir`: the one that
/// owns it, or else, as for code the system or a library that is a box
/// owns, each whose code is in the package or depends on it.
pub(crate) fn holders(
    facts: &Facts,
    plan: &Plan,
    drafts: &[Draft],
    dir: &str,
    at: &str,
) -> BTreeSet<usize> {
    let holds = |path: &String| path == "." || path == at || within(path, at);
    let reach = |path: &String| if path == "." { 0 } else { path.len() + 1 };
    let owned = plan.containers.iter().take(drafts.len()).enumerate();
    let owned = owned.flat_map(|(at, container)| container.owns.iter().map(move |path| (path, at)));
    let nearest = owned
        .filter(|(path, _)| holds(path))
        .max_by_key(|(path, _)| reach(path));
    let libraries = plan.libraries.iter().flat_map(|library| &library.owns);
    let shared =
        (plan.system_owns.iter().chain(&plan.ignore).chain(libraries)).filter(|path| holds(path));
    let shared = shared.map(reach).max();
    match nearest {
        Some((path, at)) if shared.is_none_or(|shared| shared < reach(path)) => {
            BTreeSet::from([at])
        }
        _ => users(facts, drafts, dir),
    }
}

/// Which of `drafts` the code at `places` of the package in `dir` is,
/// each place a file there as `path:line`: who holds each file, told
/// once, so that a program beside another in one package is its own
/// user; or who holds the package, of a trace no file shows.
pub(crate) fn held(
    facts: &Facts,
    plan: &Plan,
    drafts: &[Draft],
    dir: &str,
    places: &[String],
) -> BTreeSet<BTreeSet<usize>> {
    let file = |place: &String| -> String {
        let lined = place.rsplit_once(':');
        let lined = lined.filter(|(_, line)| line.bytes().all(|c| c.is_ascii_digit()));
        lined.map_or(place.as_str(), |(file, _)| file).to_owned()
    };
    let files: BTreeSet<String> = places.iter().map(file).collect();
    if files.is_empty() {
        return BTreeSet::from([holders(facts, plan, drafts, dir, dir)]);
    }
    let held = files
        .iter()
        .map(|file| holders(facts, plan, drafts, dir, file));
    held.collect()
}

/// Who a claim gives its files to.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Owner {
    Container(usize),
    /// A library that is a box, by its place among the plan's.
    Library(usize),
    System,
    Ignored,
}

/// A folder, with all under it, or a file, and who it is given to.
#[derive(Clone, Debug)]
struct Claim {
    path: String,
    owner: Owner,
}

impl Claim {
    fn holds(&self, file: &str) -> bool {
        self.path == file || self.path == "." || within(&self.path, file)
    }

    /// How much of a path it says: nothing, for the root.
    fn reach(&self) -> usize {
        if self.path == "." { 0 } else { self.path.len() }
    }

    /// Whether it holds all that `other` holds, and more.
    fn around(&self, other: &Self) -> bool {
        self.path != other.path && self.holds(&other.path)
    }
}

/// The folders and files directly in the folder `at`, the root when
/// empty, of `files`.
fn inside(files: &[String], at: &str) -> BTreeSet<String> {
    let below = files.iter().filter(|file| within(at, file));
    let entry = |file: &String| {
        let rest = file[at.len()..].trim_start_matches('/');
        join(at, rest.split('/').next().unwrap_or(rest))
    };
    below.map(entry).collect()
}

/// What of the folder `at` is left out when the claims at `owned`
/// inside it are not: all in it but them, and but what holds them.
fn around(files: &[String], at: &str, owned: &[String]) -> Vec<String> {
    let mut left = Vec::new();
    for entry in inside(files, at) {
        if owned.contains(&entry) {
            continue;
        }
        if owned.iter().any(|owned| within(&entry, owned)) {
            left.extend(around(files, &entry, owned));
        } else {
            left.push(entry);
        }
    }
    left
}

/// Gives the containers of `plan`, its system and its `ignore` the
/// folders and files of the candidates, as `ruled` says what each is.
#[expect(
    clippy::too_many_lines,
    reason = "one step of the claims after another"
)]
pub(crate) fn claimed(rules: &mut Rules<'_>, plan: &mut Plan, chosen: &Ruled, drafts: &[Draft]) {
    let facts = rules.facts;
    let at = |key: &str| drafts.iter().position(|draft| draft.key == key);
    let shared = |dir: &str| {
        let users = users(facts, drafts, dir);
        match users.iter().next() {
            Some(alone) if users.len() == 1 => Owner::Container(*alone),
            _ => Owner::System,
        }
    };
    let mut claims: Vec<Claim> = Vec::new();
    for candidate in &chosen.candidates {
        let key = candidate.key.as_str();
        let dir = if key == "." { "" } else { key };
        let whole = facts.package(dir).is_some();
        let owner = match (&candidate.role, candidate.kind) {
            (_, CandidateKind::Deployment | CandidateKind::Store | CandidateKind::Outside)
            | (Role::Outside, _) => None,
            (Role::Container, _) => at(key).map(Owner::Container),
            (Role::LeftOut, _) => Some(Owner::Ignored),
            (Role::PartOf(of), _) => at(of.trim_end_matches('/')).map(Owner::Container),
            (Role::SharedLibrary, _) => {
                let mut libraries = plan.libraries.iter();
                (libraries.position(|library| library.key == key)).map(Owner::Library)
            }
            (Role::Library, _) if whole => Some(shared(dir)),
            // The code a program alone is run from stays its package's.
            (Role::Library, CandidateKind::Program) => None,
            (Role::Library, _) => Some(Owner::System),
        };
        if let Some(owner) = owner {
            claims.push(Claim {
                path: key.to_owned(),
                owner,
            });
        }
    }

    // The source a served page shares its folder with, as the server's
    // that serves it, stays whose it is without the page.
    let pages = facts.programs.iter().filter(|program| program.served);
    for page in pages.filter(|page| at(&page.key).is_some()) {
        let without = claims.iter().filter(|claim| claim.path != page.key);
        let without: Vec<Claim> = without.cloned().collect();
        let serving =
            (facts.sources.iter()).filter(|file| within(&page.key, file) && !web::script(file));
        for file in serving {
            let holding = without.iter().filter(|claim| claim.holds(file));
            let nearest = holding.max_by_key(|claim| claim.reach());
            claims.extend(nearest.map(|claim| Claim {
                path: file.clone(),
                owner: claim.owner,
            }));
        }
    }

    // What is left out around something owned is left out piece by
    // piece, the root too, or `ael` would leave out what is owned.
    let mut carved: Vec<Claim> = Vec::new();
    for claim in &claims {
        let owned: Vec<String> = (claims.iter())
            .filter(|other| other.owner != Owner::Ignored && claim.around(other))
            .map(|other| other.path.clone())
            .collect();
        if claim.owner == Owner::Ignored && !owned.is_empty() {
            let at = if claim.path == "." { "" } else { &claim.path };
            let left = around(&facts.sources, at, &owned);
            carved.extend(left.into_iter().map(|path| Claim {
                path,
                owner: Owner::Ignored,
            }));
        } else {
            carved.push(claim.clone());
        }
    }
    let mut claims = carved;

    let owner = |claims: &[Claim], file: &str| -> Option<Owner> {
        let holding = claims.iter().filter(|claim| claim.holds(file));
        if holding.clone().any(|claim| claim.owner == Owner::Ignored) {
            return Some(Owner::Ignored);
        }
        holding
            .max_by_key(|claim| claim.reach())
            .map(|claim| claim.owner)
    };
    let mut unowned = 0;
    for file in &facts.sources {
        if owner(&claims, file).is_none() {
            unowned += 1;
            claims.push(Claim {
                path: file.clone(),
                owner: Owner::Ignored,
            });
        }
    }
    if unowned > 0 {
        rules.notes.push(format!(
            "{unowned} source files no candidate holds are left out, each by its path"
        ));
    }

    claims.retain(|claim| facts.files.iter().any(|file| claim.holds(file)));
    // A claim inside another of the same owner says nothing more.
    let said: Vec<Claim> = claims.clone();
    claims.retain(|claim| {
        let outer = said.iter().filter(|other| other.around(claim));
        let nearest = outer.max_by_key(|other| other.reach());
        let ignored =
            (said.iter()).any(|other| other.owner == Owner::Ignored && other.around(claim));
        if claim.owner == Owner::Ignored {
            !ignored
        } else {
            nearest.is_none_or(|nearest| nearest.owner != claim.owner)
        }
    });
    claims.sort_by(|one, other| one.path.cmp(&other.path));
    claims.dedup_by(|later, first| later.path == first.path);

    for file in &facts.sources {
        if let Some(Owner::Container(at)) = owner(&claims, file) {
            plan.containers[at].files += 1;
        }
    }
    for claim in claims {
        match claim.owner {
            Owner::Container(at) => plan.containers[at].owns.push(claim.path),
            Owner::Library(at) => plan.libraries[at].owns.push(claim.path),
            Owner::System => plan.system_owns.push(claim.path),
            Owner::Ignored => plan.ignore.push(claim.path),
        }
    }
}

/// The glob that takes the folder or file `path` of `facts`, as `ael`
/// reads globs: with each character of the path that a glob reads as
/// more than itself between brackets, where it stands for itself alone.
pub(crate) fn glob(facts: &Facts, path: &str) -> String {
    if path == "." {
        return "**".to_owned();
    }
    let mut glob = String::new();
    for c in path.chars() {
        if matches!(c, '[' | ']' | '{' | '}' | '*' | '?') {
            glob.extend(['[', c, ']']);
        } else {
            glob.push(c);
        }
    }
    if !facts.files.iter().any(|file| file == path) {
        glob.push_str("/**");
    }
    glob
}
