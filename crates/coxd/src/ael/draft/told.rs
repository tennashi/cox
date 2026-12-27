//! What the agent is told of a draft: the facts of the repository as
//! compact text, in a stable order, with what the rules alone make of
//! them; the form of the meaning it may answer; what is wrong with a
//! meaning; and what was written.

use std::collections::BTreeMap;
use std::fmt::Write as _;

use super::Drafted;
use super::facts::known::tool;
use super::facts::{Facts, Folder, OutsideKind, OutsideTrace, Outsider, within};
use super::meaning::{ICONS, Role};
use super::plan::{Candidate, CandidateKind, Container, LARGE, Plan, Refused, splittable};

/// How many traces of what is outside, programs the code starts,
/// systems and globs left out, references between the folders of one
/// container, and documents are told, at most.
const OUTSIDE: usize = 40;
const PROGRAMS: usize = 40;
const LEFT: usize = 30;
const REFERENCES: usize = 30;
const DOCUMENTS: usize = 20;

/// The form of the meaning, as the agent is told it.
const FORM: &str = r#"Answer with `draft_map {"meaning": {...}}`. Every field is optional but what is said below; say only what the rules cannot know, and leave a rule's answer that is right alone.

{
  "system": { "id": "shop", "title": "Shop", "statement": "one sentence" },
  "roles": [ { "key": "<a candidate's key>", "role": "container" | "library" | "shared_library" | "left_out" | "outside" | { "part_of": "<a container's key>" }, "why": "what you read that says so" } ],
  "containers": { "<id>": { "title": "...", "statement": "...", "runtime": "...", "icon": "...", "place": { "id": "mac", "name": "The developer's Mac" } } },
  "libraries": { "<id>": { "title": "...", "statement": "..." } },
  "stores": { "<id>": { "title": "...", "statement": "...", "used_by": ["<container id>"] } },
  "more_stores": [ { "of": "<container id>", "kind": "files" | "db" | "bucket" | "queue" | "cache", "title": "Data folder", "statement": "..." } ],
  "people": [ { "id": "staff", "title": "...", "statement": "...", "uses": [ { "to": "<container id>", "purpose": "..." } ] } ],
  "outside": [ { "of": ["outside:visa", "outside:mastercard"], "id": "card_networks", "title": "...", "statement": "...", "icon": "globe",
                 "from": ["<container id>", { "id": "<container id>", "purpose": "...", "irreversible": true }], "to": ["<container id>"], "purpose": "...",
                 "interface": { "title": "...", "statement": "...", "mechanism": "api", "protocol": "HTTPS", "direction": "both", "sync": "sync" } } ],
  "lines": [ { "from": "<id>", "to": "<id>", "purpose": "...", "evidence": "apps/web/src/api.ts:12", "interface": { ... } } ],
  "parts": { "<container id>": [ { "title": "...", "statement": "...", "folders": ["apps/api/src/orders", "apps/api/src/menu"] } ] }
}

What is checked, and answered as problems with nothing written:
- A key, an id or a folder is one told above. A role's key may also be a folder or a file of the repository, to make it a container of its own or to leave it out.
- Each role has a `why`. `part_of` names the key of a container. `outside` is for a store another system owns, and for a system outside the rules left out that the system does call or start, as a program told above that is another product's; `left_out` takes a system outside off the map, as a host that is only an example.
- `library` is the rule's answer for a package nothing starts: no box, its code its one user's or the system's. Say `shared_library` of such a package only when it has a responsibility and a structure of its own and two or more containers depend on it: it is then a box inside each container whose parts import it, the same box in each, named in `libraries` by the id told back. A thin one, as shared types or helpers, stays `library`. A container has parts when it owns more than 40 source files, and a `shared_library` no part imports is a problem.
- The system, each container, store, person and system outside that is drawn has a `title`, of two to six words, and a `statement`, one sentence in the present tense of 10 to 25 words that says what it is responsible for. `containers` and `stores` are named by the ids told above. Those ids are made by rule and none is yours to change: the `title` is what a reader sees.
- A system outside is a candidate told above, with the id told there: you do not name it. An entry of `outside` says more of the candidates in its `of`: one candidate, to give it its title and statement, or several the system treats alike, as one box. It takes an `id` only with two or more candidates in `of`, where the `id` says what they are together, or with none: one candidate keeps its id, and an `id` given for it is a problem. A candidate is in one entry. An entry with no `of` is a system that leaves no trace in the dependencies or the hosts, drawn on your word: it has an `id`, and either a `to`, when it calls in, or a line of `lines` from the container that starts or calls it, as a child process that speaks a protocol on its standard streams, with its `evidence` as any line has. A problem at `outside[of <key>]` asks for an entry of `outside` with that key in its `of`.
- `outside[].from` is the containers that call a system outside, and `stores.<id>.used_by` the containers that use a store: each one whose code, or code it depends on, holds a trace of it. Left out, it is the container whose own code holds the trace, and it is asked for, as a problem, when the trace is in code several containers share. A store the infrastructure declares and no code reaches takes any container in `used_by`. `to` is the containers a system outside calls: no trace is asked for that, and it is taken on your word.
- An entry of `from` or of `to` is a container's id, or an object { "id", "purpose", "irreversible", "interface" } that says what holds of that container's line alone. The `purpose` and the `interface` of the entry of `outside` hold of each of its lines that says nothing of its own. `irreversible` is one line's: say it in the object, or in the `interface` of a line of `lines`. Said in the `interface` of an entry of `outside` that has several lines, it is a problem. The lines to one end that cross alike share an interface, and one that cannot be taken back has its own.
- `people[].uses[].to` is a container, or a system outside through which the person uses the system.
- `more_stores` adds a store no file tells of, of one container, with the id `<container id>_<kind>`: one of a kind for a container, so all the files a program keeps are one store of the kind `files`.
- `lines` draws a line the rules did not: from a container to a container or an outside system, or from a store to the container it delivers to. Its `evidence` is the file, or `file:line`, of the starting end's code that makes the exchange. A line the rules drew may be named by its two ends to give it a `purpose`.
- `parts` groups the folders of a container that owns more than 40 source files into two to nine parts, each folder in one. Left out, the largest folders are a part each.
- Every container, person and outside system has a line.
- `mechanism` is api, wire, format, plugin or stream; `direction` is one_way or both; `sync` is sync or async."#;

/// A candidate's line: its key, what it is, its role and why.
fn candidate(text: &mut String, candidate: &Candidate, id: Option<&str>) {
    let role = match (&candidate.role, id) {
        (Role::Container, Some(id)) => format!("container `{id}`"),
        (role, _) => role.said(),
    };
    let _ = writeln!(
        text,
        "- `{}`: {}. {role}: {}",
        candidate.key, candidate.what, candidate.why
    );
}

/// The folders of `container` its parts are taken from, and the imports
/// between them.
fn folders(text: &mut String, facts: &Facts, plan: &Plan, container: &Container) {
    let based: Vec<&Folder> = splittable(facts, plan, container);
    if based.len() < 2 {
        return;
    }
    let _ = writeln!(
        text,
        "`{}`, {} source files:",
        container.named.id, container.files
    );
    let listed = based
        .iter()
        .map(|folder| format!("{} ({})", folder.path, folder.files));
    let _ = writeln!(text, "  folders: {}", listed.collect::<Vec<_>>().join(", "));
    let of = |path: &str| {
        let holding = based
            .iter()
            .filter(|folder| folder.path == path || within(&folder.path, path));
        holding
            .max_by_key(|folder| folder.path.len())
            .map(|folder| folder.path.as_str())
    };
    let mut between: BTreeMap<(&str, &str), usize> = BTreeMap::new();
    for reference in &facts.references {
        if let (Some(from), Some(to)) = (of(&reference.from), of(&reference.to))
            && from != to
        {
            *between.entry((from, to)).or_default() += reference.count;
        }
    }
    let mut between: Vec<((&str, &str), usize)> = between.into_iter().collect();
    between.sort_by(|one, other| other.1.cmp(&one.1).then(one.0.cmp(&other.0)));
    let more = between.len().saturating_sub(REFERENCES);
    between.truncate(REFERENCES);
    let short = |path: &str| path.rsplit('/').next().unwrap_or(path).to_owned();
    let imports = between
        .iter()
        .map(|((from, to), count)| format!("{} → {} {count}", short(from), short(to)));
    let imports: Vec<String> = imports.collect();
    if !imports.is_empty() {
        let more = if more > 0 {
            format!(", and {more} more")
        } else {
            String::new()
        };
        let _ = writeln!(text, "  imports: {}{more}", imports.join(", "));
    }
}

/// Whether every trace of `outsider` is a program the code starts.
fn started(facts: &Facts, outsider: &Outsider) -> bool {
    let traces = facts.outside.iter().filter(|trace| trace.of == outsider.id);
    traces
        .clone()
        .all(|trace| trace.kind == OutsideKind::Program)
}

/// The programs the code starts, in a table of their own, the most
/// started first: each with its candidate's key, its role and why, in
/// how many places it is started, the first of them, and the containers
/// whose code starts it. Those only code that is left out starts are
/// told by their keys alone.
fn programs(text: &mut String, facts: &Facts, plan: &Plan) {
    let role = |key: &str| {
        let mut candidate = plan.candidates.iter();
        let candidate = candidate.find(|candidate| candidate.key == key);
        candidate.map(|candidate| &candidate.role)
    };
    let mut rows: Vec<(usize, &Outsider, Vec<&OutsideTrace>)> = Vec::new();
    for outsider in &facts.outsiders {
        let traces = facts.outside.iter().filter(|trace| trace.of == outsider.id);
        let traces: Vec<&OutsideTrace> = traces
            .filter(|trace| trace.kind == OutsideKind::Program)
            .collect();
        if !traces.is_empty() {
            let places = traces.iter().map(|trace| trace.count).sum();
            rows.push((places, outsider, traces));
        }
    }
    if rows.is_empty() {
        return;
    }
    rows.sort_by(|one, other| other.0.cmp(&one.0).then(one.1.key.cmp(&other.1.key)));
    let starters = |traces: &[&OutsideTrace]| -> Vec<&str> {
        let ids = traces
            .iter()
            .filter_map(|trace| plan.starters.get(&trace.key));
        let mut ids: Vec<&str> = ids.flatten().map(String::as_str).collect();
        ids.sort_unstable();
        ids.dedup();
        ids
    };
    let (live, left): (Vec<_>, Vec<_>) = rows
        .into_iter()
        .partition(|(_, _, traces)| !starters(traces).is_empty());
    if !live.is_empty() {
        text.push_str(
            "\nPrograms the code starts as processes of their own, the most started first \
             (key: role by rule: the programs, and what Cox knows them as; in how many places, \
             the first, the containers whose code starts it). By rule one is `outside` when Cox \
             knows it as another product's that a system needs at run time, and `left_out` when \
             every program has it under it, when it only moves the system's own files, or when \
             Cox does not know it: say `outside` of one that is another product's the system \
             needs at run time.\n",
        );
    }
    for (places, outsider, traces) in live.iter().take(PROGRAMS) {
        let role = role(&outsider.key).unwrap_or(&Role::LeftOut);
        let role = match role {
            Role::Outside => format!("outside `{}`", outsider.id),
            role => role.said(),
        };
        let mut names: Vec<String> = Vec::new();
        let mut known: Vec<&str> = Vec::new();
        for trace in traces {
            names.push(format!("`{}`", trace.value));
            known.extend(tool(&trace.value).map(|tool| tool.what));
        }
        known.dedup();
        let known = match known.as_slice() {
            [] => "not known to Cox".to_owned(),
            known => known.join(", "),
        };
        let first = traces.iter().find_map(|trace| trace.files.first());
        let _ = writeln!(
            text,
            "- `{}`: {role}: {}, {known}; {places}, {}, {}",
            outsider.key,
            names.join(" "),
            first.map_or("", String::as_str),
            starters(traces).join(" ")
        );
    }
    let more = live.iter().skip(PROGRAMS).chain(&left);
    let more: Vec<String> = more.map(|(_, one, _)| format!("`{}`", one.key)).collect();
    if !more.is_empty() {
        let _ = writeln!(
            text,
            "- and, started less or only by code that is left out: {}",
            more.join(", ")
        );
    }
}

/// The candidates of `plan` that are systems outside, but those that
/// are only programs the code starts (see [`programs`]): those drawn
/// with their traces under them, those left out in a line each.
fn outside(text: &mut String, facts: &Facts, plan: &Plan) {
    let of = |key: &str| {
        plan.candidates
            .iter()
            .find(|candidate| candidate.key == key)
    };
    let traces = |id: &str| -> Vec<&OutsideTrace> {
        facts
            .outside
            .iter()
            .filter(|trace| trace.of == id)
            .collect()
    };
    let (drawn, left): (Vec<&Outsider>, Vec<&Outsider>) = (facts.outsiders.iter())
        .filter(|one| !started(facts, one))
        .partition(|one| of(&one.key).is_some_and(|candidate| candidate.role == Role::Outside));
    if !drawn.is_empty() {
        text.push_str(
            "\nSystems outside (key: role by rule: why), each with its traces (what, where it \
             is first seen, in how many places, which containers reach it):\n",
        );
    }
    for outsider in drawn.iter().take(OUTSIDE) {
        let why = of(&outsider.key).map_or("", |candidate| candidate.why.as_str());
        let _ = writeln!(
            text,
            "- `{}`: outside `{}`: {why}",
            outsider.key, outsider.id
        );
        for trace in traces(&outsider.id) {
            let kind = match trace.kind {
                OutsideKind::Sdk => "a client",
                OutsideKind::Host => "the host",
                OutsideKind::Infra => "a resource of",
                OutsideKind::Program => "the program it starts,",
            };
            let known = trace.label.filter(|label| *label != trace.value);
            let known = known.map_or_else(String::new, |label| format!(" ({label})"));
            let at = trace.files.first().map_or("", String::as_str);
            let reach = super::plan::reaching(facts, plan, trace);
            let reach = if reach.is_empty() {
                "-".to_owned()
            } else {
                reach.join(" ")
            };
            let aside = if trace.code { "" } else { ", not in code" };
            let _ = writeln!(
                text,
                "  - {kind} {}{known}, {at}, {}{aside}, {reach}",
                trace.value, trace.count
            );
        }
    }
    if drawn.len() > OUTSIDE {
        let more = drawn[OUTSIDE..].iter().map(|one| format!("`{}`", one.key));
        let _ = writeln!(
            text,
            "- and, with traces not told: {}",
            more.collect::<Vec<_>>().join(", ")
        );
    }
    if !left.is_empty() {
        text.push_str(
            "\nSystems outside the rules leave out, as only comments, documents, tests, a \
             developer's tools or code that is left out name them (key: a host or a client, \
             where):\n",
        );
        let told = left.iter().take(LEFT).map(|outsider| {
            let first = traces(&outsider.id).into_iter().next();
            let host = first.map_or("", |trace| trace.value.as_str());
            let at = first
                .and_then(|trace| trace.files.first())
                .map_or("", String::as_str);
            format!("- `{}`: {host}, {at}\n", outsider.key)
        });
        text.extend(told);
        if left.len() > LEFT {
            let _ = writeln!(text, "- and {} more", left.len() - LEFT);
        }
    }
}

/// What the agent is told of the repository whose facts are `facts`,
/// with `plan` what the rules alone make of them: every candidate with
/// its role and why, the stores, the traces of what is outside, the
/// folders of each large container, the documents to read, and the form
/// of the meaning.
#[expect(
    clippy::too_many_lines,
    reason = "one section of the text after another"
)]
pub(crate) fn facts(facts: &Facts, plan: &Result<Plan, Refused>) -> String {
    let mut text = format!(
        "The repository `{}`, as its files say it: what could be a box of its C4 map, with \
         what the rules make of each. Cox writes `.ael/` and `.cox/` itself from this and \
         from the meaning you answer, so read the documents and the code, then say what is \
         wrong here and what no file says: who uses the system, what is outside it, what \
         each box is called and is for.\n",
        facts.name
    );
    // What is wrong with the rules' own plan is told with the plan as
    // it stands, so that the candidates are there to settle it with.
    let (plan, wrong) = match plan {
        Ok(plan) => (plan, Vec::new()),
        Err(refused) => {
            let Some(plan) = refused.plan.as_deref() else {
                text.push_str("\nThe rules alone make no plan of it:\n");
                for problem in refused.told() {
                    let _ = writeln!(text, "- {problem}");
                }
                return text;
            };
            (plan, refused.told())
        }
    };
    if !wrong.is_empty() {
        text.push_str(
            "\nThe rules alone leave this wrong, for the meaning to settle before anything is \
             written:\n",
        );
        for problem in wrong {
            let _ = writeln!(text, "- {problem}");
        }
    }
    let id = |key: &str| {
        let container = plan
            .containers
            .iter()
            .find(|container| container.key == key);
        container.map(|container| container.named.id.as_str())
    };
    let _ = writeln!(text, "\nThe system: `{}`.", plan.system.id);
    let sections = [
        (
            "Programs and packages",
            &[CandidateKind::Program, CandidateKind::Package][..],
        ),
        ("Where they are deployed", &[CandidateKind::Deployment][..]),
        ("Stores", &[CandidateKind::Store][..]),
        (
            "Source in no package",
            &[CandidateKind::Loose, CandidateKind::Folder][..],
        ),
    ];
    for (title, kinds) in sections {
        let of: Vec<&Candidate> = (plan.candidates.iter())
            .filter(|candidate| kinds.contains(&candidate.kind))
            .collect();
        if of.is_empty() {
            continue;
        }
        let _ = writeln!(text, "\n{title} (key: what it is. role by rule: why):");
        for one in of {
            candidate(&mut text, one, id(&one.key));
        }
    }
    let owned: Vec<&Container> = (plan.containers.iter())
        .filter(|container| !container.owns.is_empty())
        .collect();
    if !owned.is_empty() || !plan.system_owns.is_empty() {
        text.push_str("\nWho owns the code, by rule:\n");
        if !plan.system_owns.is_empty() {
            let _ = writeln!(
                text,
                "- the system, what several containers use: {}",
                plan.system_owns.join(", ")
            );
        }
        for container in owned {
            let _ = writeln!(
                text,
                "- `{}`, {} source files: {}",
                container.named.id,
                container.files,
                container.owns.join(", ")
            );
        }
    }
    if !plan.lines.is_empty() {
        text.push_str("\nLines the rules draw:\n");
        let own = |id: &str| plan.container(id).is_some();
        for line in plan
            .lines
            .iter()
            .filter(|line| own(&line.from) && own(&line.to))
        {
            let _ = writeln!(text, "- `{}` → `{}`", line.from, line.to);
        }
    }
    outside(&mut text, facts, plan);
    programs(&mut text, facts, plan);
    let large: Vec<&Container> = (plan.containers.iter())
        .filter(|container| container.files > LARGE)
        .collect();
    if !large.is_empty() {
        let _ = writeln!(
            text,
            "\nContainers of more than {LARGE} source files, which have parts: their folders, \
             with how many source files each holds, and how often one imports another."
        );
        for container in large {
            folders(&mut text, facts, plan, container);
            if let Some(parts) = plan.parts.get(&container.named.id) {
                let parts = parts.iter().map(|part| part.folders.join("+"));
                let _ = writeln!(
                    text,
                    "  parts by rule: {}",
                    parts.collect::<Vec<_>>().join(", ")
                );
            }
        }
    }
    if !plan.notes.is_empty() {
        text.push_str("\nWhat the rules could not settle, each for the meaning to say:\n");
        for note in &plan.notes {
            let _ = writeln!(text, "- {note}");
        }
    }
    if !facts.documents.is_empty() {
        let shown = facts.documents.iter().take(DOCUMENTS).cloned();
        let _ = writeln!(
            text,
            "\nDocuments to read: {}",
            shown.collect::<Vec<_>>().join(", ")
        );
    }
    let _ = write!(text, "\n{FORM}\n- `icon` is one of {}.", ICONS.join(", "));
    text
}

/// The boxes of `plan`, each kind in a line, by their ids.
fn boxes(text: &mut String, plan: &Plan) {
    let listed = [
        ("Containers", ids(plan, Kind::Container)),
        ("Stores", ids(plan, Kind::Store)),
        ("Libraries", ids(plan, Kind::Library)),
        ("People", ids(plan, Kind::Person)),
        ("Outside", ids(plan, Kind::Outside)),
    ];
    for (what, ids) in listed {
        if !ids.is_empty() {
            let ids: Vec<String> = ids.iter().map(|id| format!("`{id}`")).collect();
            let _ = write!(text, "\n{what}: {}.", ids.join(", "));
        }
    }
}

/// What a box is, in the order the boxes are told.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Kind {
    Container,
    Store,
    Library,
    Person,
    Outside,
}

/// The ids of the boxes of `plan` that are a `kind`.
fn ids(plan: &Plan, kind: Kind) -> Vec<&str> {
    let containers = plan.containers.iter().map(|one| {
        let kind = if one.store.is_some() {
            Kind::Store
        } else {
            Kind::Container
        };
        (kind, one.named.id.as_str())
    });
    let around = plan.around.iter().map(|one| {
        let kind = if one.person {
            Kind::Person
        } else {
            Kind::Outside
        };
        (kind, one.named.id.as_str())
    });
    let libraries = plan.libraries.iter();
    let libraries = libraries.map(|one| (Kind::Library, one.named.id.as_str()));
    let of = (containers.chain(libraries).chain(around)).filter(|(of, _)| *of == kind);
    of.map(|(_, id)| id).collect()
}

/// The box of `plan` a problem about `about` is told under: the one
/// with that id, or whose part has it.
fn told_under<'p>(plan: &'p Plan, about: &str) -> Option<&'p str> {
    let around = plan.around.iter().find(|one| one.named.id == about);
    let parted = plan.parts.iter().find_map(|(container, parts)| {
        let has = parts.iter().any(|part| part.named.id == about);
        has.then_some(container.as_str())
    });
    let library = plan.libraries.iter().find(|one| one.named.id == about);
    (plan.container(about).map(|one| one.named.id.as_str()))
        .or(library.map(|one| one.named.id.as_str()))
        .or(around.map(|one| one.named.id.as_str()))
        .or(parted)
}

/// What is wrong with a meaning, as the agent is told it: the boxes as
/// they stand with it, then what is wrong with the meaning as a whole,
/// then what is wrong with each box, in the order the boxes are told.
pub(crate) fn problems(refused: &Refused) -> String {
    let problems = &refused.problems;
    let mut text = format!(
        "Nothing was written: the meaning has {} to fix. Fix each, and call draft_map with \
         the whole meaning again.",
        if problems.len() == 1 {
            "a problem".to_owned()
        } else {
            format!("{} problems", problems.len())
        }
    );
    let Some(plan) = &refused.plan else {
        for problem in problems {
            let _ = write!(text, "\n- {}", problem.told);
        }
        return text;
    };
    let _ = write!(
        text,
        "\nThe boxes of `{}` as they stand, by their ids:",
        plan.system.id
    );
    boxes(&mut text, plan);
    let under = |about: &Option<String>| about.as_deref().and_then(|about| told_under(plan, about));
    let whole = problems
        .iter()
        .filter(|problem| under(&problem.about).is_none());
    for problem in whole {
        let _ = write!(text, "\n- {}", problem.told);
    }
    let kinds = [
        Kind::Container,
        Kind::Store,
        Kind::Library,
        Kind::Person,
        Kind::Outside,
    ];
    for id in kinds.iter().flat_map(|kind| ids(plan, *kind)) {
        let mut of = (problems.iter()).filter(|problem| under(&problem.about) == Some(id));
        if let Some(first) = of.next() {
            let _ = write!(text, "\n`{id}`:\n- {}", first.told);
        }
        for problem in of {
            let _ = write!(text, "\n- {}", problem.told);
        }
    }
    text
}

/// What was written, as the agent is told it.
pub(crate) fn written(drafted: &Drafted) -> String {
    let plan = &drafted.plan;
    let mut text = format!(
        "Wrote the map of `{}`, {} files: {}.",
        plan.system.id,
        drafted.files.len(),
        drafted.files.join(", ")
    );
    boxes(&mut text, plan);
    let parted: Vec<String> = (plan.parts.iter())
        .map(|(container, parts)| format!("`{container}` ({})", parts.len()))
        .collect();
    if !parted.is_empty() {
        let _ = write!(text, "\nWith parts: {}.", parted.join(", "));
    }
    let _ = write!(
        text,
        "\n{} lines, {} interfaces.",
        plan.lines.len(),
        plan.interfaces.len()
    );
    if !plan.ignore.is_empty() {
        let left = plan.ignore.iter().take(LEFT);
        let left: Vec<String> = left.map(|path| format!("`{path}`")).collect();
        let more = plan.ignore.len().saturating_sub(LEFT);
        let more = if more > 0 {
            format!(", and {more} more")
        } else {
            String::new()
        };
        let _ = write!(
            text,
            "\nLeft out of the map, {} folders and files: {}{more}.",
            plan.ignore.len(),
            left.join(", ")
        );
    }
    for note in &plan.notes {
        let _ = write!(text, "\n- {note}");
    }
    text
}
