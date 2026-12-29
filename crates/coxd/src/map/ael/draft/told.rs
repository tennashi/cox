//! What the agent is told of a draft: the facts of the repository as
//! compact text, in a stable order, with what the rules alone make of
//! them; the form of the meaning it may answer; what is wrong with a
//! meaning; and what was written.

use std::collections::BTreeMap;
use std::fmt::Write as _;

use super::Drafted;
use super::facts::known::tool;
use super::facts::{Facts, OutsideKind, OutsideTrace, Outsider};
use super::meaning::{ICONS, Role};
use super::plan::{Candidate, CandidateKind, Container, Owners, Plan, Refused, SPLIT_ABOVE, Size};
use crate::map::ael::structure::crowding;

/// How many traces of what is outside, programs the code starts,
/// systems and globs left out, imports between the parts of one box,
/// and documents are told, at most.
const OUTSIDE: usize = 40;
const PROGRAMS: usize = 40;
const LEFT: usize = 30;
const REFERENCES: usize = 30;
const DOCUMENTS: usize = 20;

/// What stands in [`FORM`] for how many types a box shows at most
/// before it is split.
const TYPES: &str = "{SPLIT_ABOVE}";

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
  "parts": { "<part id>": { "title": "...", "statement": "..." } },
  "split": ["<box id>"],
  "uses": [ { "from": "<part id>", "to": "<part id, or the id of a library that is a box>", "purpose": "...", "evidence": "crates/shop/src/orders/paid.rs:71" } ]
}

What is checked, and answered as problems with nothing written:
- A key, an id or a folder is one told above. A role's key may also be a folder or a file of the repository, to make it a container of its own or to leave it out.
- Each role has a `why`. `part_of` names the key of a container. `outside` is for a store another system owns, and for a system outside the rules left out that the system does call or start, as a program told above that is another product's; `left_out` takes a system outside off the map, as a host that is only an example.
- `library` is the rule's answer for a package nothing starts: no box, its code its one user's or the system's. Say `shared_library` of such a package only when it has a responsibility and a structure of its own and two or more containers depend on it: it is then a box inside each container whose parts import it, the same box in each, named in `libraries` by the id told back. It has parts of its own as a container has. A thin one, as shared types or helpers, stays `library`. A `shared_library` no part of a container imports is a problem: `split` gives a container parts.
- The system, each container, store, library that is a box, part, person and system outside that is drawn has a `title`, of two to six words, and a `statement`, one sentence in the present tense of 10 to 25 words that says what it is responsible for. `containers`, `stores`, `libraries` and `parts` are named by the ids told above. Those ids are made by rule and none is yours to change: the `title` is what a reader sees.
- A system outside is a candidate told above, with the id told there: you do not name it. An entry of `outside` says more of the candidates in its `of`: one candidate, to give it its title and statement, or several the system treats alike, as one box. It takes an `id` only with two or more candidates in `of`, where the `id` says what they are together, or with none: one candidate keeps its id, and an `id` given for it is a problem. A candidate is in one entry. An entry with no `of` is a system that leaves no trace in the dependencies or the hosts, drawn on your word: it has an `id`, and either a `to`, when it calls in, or a line of `lines` from the container that starts or calls it, as a child process that speaks a protocol on its standard streams, with its `evidence` as any line has. A problem at `outside[of <key>]` asks for an entry of `outside` with that key in its `of`.
- `outside[].from` is the containers that call a system outside, and `stores.<id>.used_by` the containers that use a store: each one whose code, or code it depends on, holds a trace of it. Left out, it is the container whose own code holds the trace, and it is asked for, as a problem, when the trace is in code several containers share. A store the infrastructure declares and no code reaches takes any container in `used_by`. `to` is the containers a system outside calls: no trace is asked for that, and it is taken on your word.
- An entry of `from` or of `to` is a container's id, or an object { "id", "purpose", "irreversible", "interface" } that says what holds of that container's line alone. The `purpose` and the `interface` of the entry of `outside` hold of each of its lines that says nothing of its own. `irreversible` is one line's: say it in the object, or in the `interface` of a line of `lines`. Said in the `interface` of an entry of `outside` that has several lines, it is a problem. The lines to one end that cross alike share an interface, and one that cannot be taken back has its own.
- `people[].uses[].to` is a container, or a system outside through which the person uses the system.
- `more_stores` adds a store no file tells of, of one container, with the id `<container id>_<kind>`: one of a kind for a container, so all the files a program keeps are one store of the kind `files`.
- `lines` draws a line the rules did not: from a container to a container or an outside system, or from a store to the container it delivers to. Its `evidence` is the file, or `file:line`, of the starting end's code that makes the exchange. A line the rules drew may be named by its two ends to give it a `purpose`.
- A part is one module of its box: one folder of its source with the file that enters it, one file that is a module by itself, or one package the box owns. The rules make the parts, and none is yours to group, to add or to take away: a box with two or more modules has a part for each when the scan counts more than {SPLIT_ABOVE} types in it, and each part is split the same way, to any depth. `parts` says the `title` and the `statement` of each part, by its id told above.
- `split` names boxes the rules left whole that are to have a part for each module too: a container, a library that is a box or a part, of those told above with two or more modules. It is for an `unsplit-submodules` that `show_map` tells of such a box, which the scan does not see: there the map is fixed. One module with none under it, as one file or one flat folder, has nothing to split by, and naming it is a problem: what `show_map` tells of it as `mixed-responsibilities` is true of the code, as is a `crowded-level`. The map is as the code is there, so tell the human: nothing in the meaning makes it go away, and no part is left out to hide it.
- `uses` draws a line between parts that the scan of the imports did not see and `show_map` tells as `undeclared-dependency`, as a call of a method with no import. `from` is a part, and `to` a part under the same container or the same library, or a library that is a box when `from` is under a container: the two differ and neither is inside the other. Its `evidence` is the file, or `file:line`, that makes the use, in the code `from` owns. A line the rules drew may be named to give it a `purpose`. A line between containers is in `lines`, where a part is no end.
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

/// How often the parts right inside each box of `plan` import one
/// another, by the box's id.
type Imports<'p> = BTreeMap<&'p str, BTreeMap<(&'p str, &'p str), usize>>;

fn imports<'p>(facts: &Facts, plan: &'p Plan) -> Imports<'p> {
    let owners = Owners::of(plan);
    let mut imports: Imports<'p> = BTreeMap::new();
    for reference in &facts.references {
        let from = owners.part(&reference.from);
        let to = owners.part(&reference.to);
        let apart = from.zip(to).and_then(|(from, to)| owners.apart(from, to));
        if let Some((around, from, to)) = apart {
            let between = imports.entry(around).or_default();
            *between.entry((from, to)).or_default() += reference.count;
        }
    }
    imports
}

/// The source files and the types of the box `id` of `plan`, in words.
fn sized(plan: &Plan, id: &str) -> String {
    let Size { files, types, .. } = plan.sizes.get(id).copied().unwrap_or_default();
    format!("{files} source files, {types} types")
}

/// The parts of the box `id` of `plan`, each in a line under `indent`
/// with what it owns and how much it holds, its own parts under it,
/// then how often the parts of `id` import one another.
fn parts(text: &mut String, plan: &Plan, imports: &Imports<'_>, id: &str, indent: &str) {
    for part in plan.parts.get(id).into_iter().flatten() {
        let _ = writeln!(
            text,
            "{indent}- `{}`: {}; {}",
            part.named.id,
            part.owns.join(", "),
            sized(plan, &part.named.id)
        );
        parts(text, plan, imports, &part.named.id, &format!("{indent}  "));
    }
    let Some(between) = imports.get(id) else {
        return;
    };
    let mut between: Vec<(&(&str, &str), &usize)> = between.iter().collect();
    between.sort_by(|one, other| other.1.cmp(one.1).then(one.0.cmp(other.0)));
    let more = between.len().saturating_sub(REFERENCES);
    between.truncate(REFERENCES);
    let within = format!("{id}_");
    let short = |part: &str| part.strip_prefix(&within).unwrap_or(part).to_owned();
    let told = between
        .iter()
        .map(|((from, to), count)| format!("{} → {} {count}", short(from), short(to)));
    let told: Vec<String> = told.collect();
    let more = if more > 0 {
        format!(", and {more} more")
    } else {
        String::new()
    };
    let _ = writeln!(text, "{indent}imports: {}{more}", told.join(", "));
}

/// The ids of the containers and the libraries that are boxes of
/// `plan`, in the order they are told.
fn tops(plan: &Plan) -> impl Iterator<Item = &str> {
    let containers = plan.containers.iter().map(|one| one.named.id.as_str());
    containers.chain(plan.libraries.iter().map(|one| one.named.id.as_str()))
}

/// The boxes of `plan` whose parts are no peers but hang together, as
/// the imports of `facts` tell it, each as a sentence.
pub(super) fn crowded(facts: &Facts, plan: &Plan) -> Vec<String> {
    let imports = imports(facts, plan);
    let crowded = plan.parts.iter().filter(|(id, parts)| {
        let parts: Vec<&str> = parts.iter().map(|part| part.named.id.as_str()).collect();
        let between = imports.get(id.as_str()).into_iter().flatten();
        !crowding(&parts, between.map(|(ends, _)| *ends)).is_empty()
    });
    let told = |(id, parts): (&String, &Vec<_>)| {
        format!(
            "`{id}` has {} modules right under it, and a part for each, which are no \
             independent peers but import one another. That is true of the code, and the map \
             is as the code is: it is left as it is, no part is left out to hide it, and \
             nothing in the meaning makes it go away. Tell the human.",
            parts.len()
        )
    };
    crowded.map(told).collect()
}

/// The boxes of `plan` that have parts, as a tree, and those the rules
/// left whole that `split` can split.
fn split(text: &mut String, facts: &Facts, plan: &Plan) {
    let imports = imports(facts, plan);
    let parted: Vec<&str> = tops(plan)
        .filter(|id| plan.parts.contains_key(*id))
        .collect();
    if !parted.is_empty() {
        let _ = writeln!(
            text,
            "\nBoxes with parts, as a tree: a box with two or more modules has a part for each \
             when the scan counts more than {SPLIT_ABOVE} types in it, and so has each part (id: \
             what it owns; how much it holds). Under the parts of a box, how often one imports \
             another."
        );
    }
    for id in parted {
        let _ = writeln!(text, "`{id}`: {}", sized(plan, id));
        parts(text, plan, &imports, id, "  ");
    }
    for crowded in crowded(facts, plan) {
        let _ = writeln!(text, "{crowded}");
    }
    let whole = plan.sizes.iter();
    let whole = whole.filter(|(id, size)| size.modules >= 2 && !plan.parts.contains_key(*id));
    let whole: Vec<String> = whole
        .map(|(id, size)| format!("- `{id}`: {} modules, {}", size.modules, sized(plan, id)))
        .collect();
    if !whole.is_empty() {
        let _ = writeln!(
            text,
            "\nBoxes the rules leave whole that have two or more modules (id: its modules, how \
             much it holds). Where `show_map` tells `unsplit-submodules` of one of these, the \
             map is to be fixed: name it in `split`, which gives it a part for each module. \
             What it tells as `mixed-responsibilities` is true of the code, so tell the \
             human, and nothing in the meaning makes it go away.\n{}",
            whole.join("\n")
        );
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
/// parts of each box that has some, the documents to read, and the form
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
    split(&mut text, facts, plan);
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
    let form = FORM.replace(TYPES, &SPLIT_ABOVE.to_string());
    let _ = write!(text, "\n{form}\n- `icon` is one of {}.", ICONS.join(", "));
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
/// with that id, or the container or the library a part with it is
/// inside of.
fn told_under<'p>(plan: &'p Plan, about: &str) -> Option<&'p str> {
    let around = plan.around.iter().find(|one| one.named.id == about);
    let parted = |id: &&'p str| {
        let mut parts = plan.parts.iter();
        parts.find_map(|(around, parts)| {
            let has = parts.iter().any(|part| part.named.id == *id);
            has.then_some(around.as_str())
        })
    };
    let own = plan.parts.values().flatten();
    let part = own
        .map(|part| part.named.id.as_str())
        .find(|id| *id == about);
    let top = part.and_then(|part| std::iter::successors(Some(part), parted).last());
    let library = plan.libraries.iter().find(|one| one.named.id == about);
    (plan.container(about).map(|one| one.named.id.as_str()))
        .or(library.map(|one| one.named.id.as_str()))
        .or(around.map(|one| one.named.id.as_str()))
        .or(top)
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

/// The box `id` of `plan` that has parts, in a line under `indent`
/// with how many it has, and each of its parts that has some under it.
fn counted(text: &mut String, plan: &Plan, id: &str, indent: &str) {
    let Some(parts) = plan.parts.get(id) else {
        return;
    };
    let _ = write!(text, "\n{indent}- `{id}`: {} parts", parts.len());
    for part in parts {
        counted(text, plan, &part.named.id, &format!("{indent}  "));
    }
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
    if !plan.parts.is_empty() {
        text.push_str("\nWith parts, each box with how many are right inside it:");
    }
    for id in tops(plan) {
        counted(&mut text, plan, id, "");
    }
    for crowded in &drafted.crowded {
        let _ = write!(text, "\n{crowded}");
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
