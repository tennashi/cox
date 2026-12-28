//! The lines of the map, and what crosses them: from each container to
//! the stores it uses, as the facts say; between the system and what is
//! around it, and between its containers, as the meaning says, each
//! checked against the facts; and between the parts of a container or
//! of a library, as their files import each other.

use std::collections::{BTreeMap, BTreeSet};

use super::owns::{holders, reach};
use super::stores::Kept;
use super::{
    Around, Container, Draft, Interface, Line, Named, Owners, Plan, Rules, free, left_out,
};
use crate::map::ael::draft::facts::{Facts, OutsideKind, OutsideTrace, within};
use crate::map::ael::draft::meaning::{self, Role};

/// What a line's end is.
#[derive(Clone, Copy, PartialEq, Eq)]
enum End {
    Container,
    Store,
    Person,
    Outside,
}

/// What crosses a line and tells one boundary from another: the lines
/// to one end that cross alike share an interface. In the order of its
/// fields, so that of two the one that can be taken back comes first.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
struct Boundary {
    irreversible: bool,
    mechanism: String,
    protocol: Option<String>,
    direction: String,
    sync: String,
}

/// What crosses one line, as far as it is said.
#[derive(Clone, Debug)]
struct Crossed {
    boundary: Boundary,
    title: Option<String>,
    statement: Option<String>,
}

/// The lines to one end, those that cross alike together, each with
/// the container it starts from.
type Alike<'d> = BTreeMap<&'d Boundary, Vec<(&'d str, &'d Crossed)>>;

impl Default for Crossed {
    fn default() -> Self {
        Self {
            boundary: Boundary {
                irreversible: false,
                mechanism: "api".to_owned(),
                protocol: None,
                direction: "both".to_owned(),
                sync: "sync".to_owned(),
            },
            title: None,
            statement: None,
        }
    }
}

impl Crossed {
    /// Takes what `said` says of it, but whether it can be taken back,
    /// which is said of a line and not of all that cross alike.
    fn take(&mut self, said: &meaning::Interface) {
        let take = |field: &mut String, said: &Option<String>| {
            if let Some(said) = said {
                field.clone_from(said);
            }
        };
        take(&mut self.boundary.mechanism, &said.mechanism);
        take(&mut self.boundary.direction, &said.direction);
        take(&mut self.boundary.sync, &said.sync);
        self.boundary.protocol = said.protocol.clone().or(self.boundary.protocol.take());
        self.title = said.title.clone().or(self.title.take());
        self.statement = said.statement.clone().or(self.statement.take());
    }
}

/// How a line crosses to its end: what is said of the crossing, the
/// most general first, and whether this line's exchange cannot be taken
/// back.
#[derive(Clone, Copy, Default)]
struct Crossing<'m> {
    said: [Option<&'m meaning::Interface>; 2],
    irreversible: bool,
}

impl<'m> Crossing<'m> {
    /// How the line at the end `end` of a system outside crosses, of
    /// which `shared` is said for all its lines: as its own end says,
    /// or else as all do. That the exchange cannot be taken back is
    /// said of all only where the line is `alone`.
    fn of(
        shared: Option<&'m meaning::Interface>,
        end: Option<&'m meaning::End>,
        alone: bool,
    ) -> Self {
        let own = end.and_then(|end| end.interface.as_ref());
        let said = |one: &meaning::Interface| one.irreversible;
        Self {
            said: [shared, own],
            irreversible: end.is_some_and(|end| end.irreversible)
                || own.is_some_and(said)
                || (alone && shared.is_some_and(said)),
        }
    }
}

/// The lines as they are drawn, each line once, with what crosses each
/// that crosses an interface.
struct Drawn<'p> {
    plan: &'p mut Plan,
    lines: BTreeMap<(String, String), Line>,
    crossed: BTreeMap<(String, String), Crossed>,
}

impl Drawn<'_> {
    /// What the component `id` is, with its id.
    fn end(&self, id: &str) -> Option<(End, String)> {
        if let Some(container) = self.plan.container(id) {
            let end = if container.store.is_some() {
                End::Store
            } else {
                End::Container
            };
            return Some((end, container.named.id.clone()));
        }
        let around = self.plan.around.iter().find(|one| one.named.id == id)?;
        let end = if around.person {
            End::Person
        } else {
            End::Outside
        };
        Some((end, around.named.id.clone()))
    }

    /// The ids a line may end at, of the ends `ends`.
    fn ids(&self, ends: &[End]) -> Vec<String> {
        let containers = self.plan.containers.iter().map(|one| &one.named.id);
        let around = self.plan.around.iter().map(|one| &one.named.id);
        let ids = containers.chain(around);
        ids.filter(|id| self.end(id).is_some_and(|(end, _)| ends.contains(&end)))
            .cloned()
            .collect()
    }

    /// Draws the line from `from` to `to`, for `purpose` or else for
    /// what `made` says of their titles; across an interface of `to`
    /// as `crossing` says, when it crosses one.
    fn line(
        &mut self,
        from: &str,
        to: &str,
        purpose: Option<&String>,
        made: &str,
        crossing: Option<Crossing<'_>>,
    ) {
        let key = (from.to_owned(), to.to_owned());
        if let Some(crossing) = crossing {
            let crossed = self.crossed.entry(key.clone()).or_default();
            for said in crossing.said.into_iter().flatten() {
                crossed.take(said);
            }
            crossed.boundary.irreversible |= crossing.irreversible;
        }
        let made = format!("{} {made} {}.", self.plan.title(from), self.plan.title(to));
        let line = self.lines.entry(key).or_insert_with(|| Line {
            from: from.to_owned(),
            to: to.to_owned(),
            purpose: made,
            via: None,
        });
        if let Some(purpose) = purpose {
            line.purpose.clone_from(purpose);
        }
    }

    /// The interfaces the lines cross, each line told the one it
    /// crosses: of the lines to one end, those that cross alike share
    /// one, but a line whose exchange cannot be taken back has its own,
    /// as an interface's boundary is of one pair of ends. The first of
    /// an end is `<end>_api`, the one that can be taken back where
    /// there is one; another is named after what differs, `write` for
    /// what cannot be taken back, or else its caller.
    fn interfaces(&mut self) -> Vec<Interface> {
        let mut ends: BTreeMap<&str, Alike<'_>> = BTreeMap::new();
        for ((from, to), crossed) in &self.crossed {
            let alike = ends.entry(to).or_default();
            (alike.entry(&crossed.boundary).or_default()).push((from, crossed));
        }
        let mut taken: BTreeSet<String> = BTreeSet::new();
        let mut interfaces: Vec<Interface> = Vec::new();
        for (to, alike) in ends {
            let groups = alike.into_iter().flat_map(|(boundary, lines)| {
                let apart = boundary.irreversible;
                let size = if apart { 1 } else { lines.len() };
                let groups: Vec<Vec<(&str, &Crossed)>> =
                    lines.chunks(size).map(<[_]>::to_vec).collect();
                groups.into_iter().map(move |lines| (boundary, lines))
            });
            let title = self.plan.title(to).to_owned();
            let mut first: Option<&Boundary> = None;
            for (boundary, lines) in groups {
                let caller = lines[0].0;
                let writes =
                    boundary.irreversible && first.is_some_and(|first| !first.irreversible);
                let wanted = match first {
                    None => vec![format!("{to}_api")],
                    Some(_) if writes => {
                        vec![
                            format!("{to}_write_api"),
                            format!("{to}_{caller}_write_api"),
                        ]
                    }
                    Some(_) => vec![format!("{to}_{caller}_api")],
                };
                let last = wanted.len() - 1;
                let free_one = wanted.iter().find(|id| !taken.contains(*id));
                let id = match free_one {
                    Some(id) => {
                        taken.insert(id.clone());
                        id.clone()
                    }
                    None => free(&mut taken, &wanted[last], "api"),
                };
                let by = self.plan.title(caller);
                let made = match first {
                    None => (
                        format!("{title} API"),
                        format!(
                            "What the callers of {title} send it, and what it answers them on \
                             the same exchange."
                        ),
                    ),
                    Some(_) if writes => (
                        format!("{title} API for changes"),
                        format!(
                            "What {by} sends {title} to change what cannot be taken back, and \
                             what it answers."
                        ),
                    ),
                    Some(_) => (
                        format!("{title} API for {by}"),
                        format!(
                            "What {by} sends {title}, and what it answers on the same exchange."
                        ),
                    ),
                };
                let said = |of: fn(&Crossed) -> &Option<String>| {
                    lines.iter().find_map(|(_, crossed)| of(crossed).clone())
                };
                first = first.or(Some(boundary));
                interfaces.push(Interface {
                    named: Named {
                        id,
                        title: said(|crossed| &crossed.title).unwrap_or(made.0),
                        statement: said(|crossed| &crossed.statement).unwrap_or(made.1),
                    },
                    mechanism: boundary.mechanism.clone(),
                    protocol: boundary.protocol.clone(),
                    direction: boundary.direction.clone(),
                    sync: boundary.sync.clone(),
                    irreversible: boundary.irreversible,
                    callers: lines.iter().map(|(from, _)| (*from).to_owned()).collect(),
                    to: to.to_owned(),
                });
            }
        }
        for interface in &interfaces {
            for from in &interface.callers {
                let key = (from.clone(), interface.to.clone());
                if let Some(line) = self.lines.get_mut(&key) {
                    line.via = Some(interface.named.id.clone());
                }
            }
        }
        interfaces
    }
}

/// Whether the container `id` of `plan` can reach `trace`: the trace is
/// in its package, or in one its package depends on, that is not left
/// out. A trace in no package, as one of the infrastructure, any
/// container reaches.
fn reaches(facts: &Facts, plan: &Plan, id: &str, trace: &OutsideTrace) -> bool {
    let code = plan
        .container(id)
        .and_then(|container| container.code.as_deref());
    let reached = code.map(|code| reach(facts, code));
    let seen = |at: &String| !left_out(&plan.candidates, at);
    trace.packages.is_empty()
        || reached.is_some_and(|reached| {
            let mut seen = trace.packages.iter().filter(|at| seen(at));
            seen.any(|at| reached.contains(at))
        })
}

/// The containers of `plan` with code that can reach `trace`, by their
/// ids; none for a trace in no package, which says no caller.
pub(crate) fn reaching(facts: &Facts, plan: &Plan, trace: &OutsideTrace) -> Vec<String> {
    if trace.packages.is_empty() {
        return Vec::new();
    }
    let code = plan
        .containers
        .iter()
        .filter(|container| container.store.is_none());
    let ids = code.map(|container| &container.named.id);
    ids.filter(|id| reaches(facts, plan, id, trace))
        .cloned()
        .collect()
}

/// A system outside as it is drawn: what the meaning says of it, and
/// the traces of the candidates it is.
struct Outer<'m> {
    id: String,
    /// Where the meaning says it, or would.
    path: String,
    said: Option<&'m meaning::Outside>,
    traces: Vec<&'m OutsideTrace>,
}

/// The systems outside of `plan`: each candidate the rules or the
/// meaning draw, those the meaning merges as one, and what the meaning
/// says calls in with no trace.
#[expect(
    clippy::too_many_lines,
    reason = "one entry of the meaning after another, each checked against the facts"
)]
fn outers<'m>(rules: &mut Rules<'m>, plan: &Plan) -> Vec<Outer<'m>> {
    let facts = rules.facts;
    let meaning = rules.meaning;
    let role = |key: &str| {
        let candidate = plan
            .candidates
            .iter()
            .find(|candidate| candidate.key == key);
        candidate.map(|candidate| (candidate.role == Role::Outside, candidate.said))
    };
    // An id the system, a container or a store has already is no
    // outside system's: the candidate gives way, whatever the meaning
    // says of it or of the others, after those that keep their ids.
    let mut taken: BTreeSet<String> = (plan.containers.iter())
        .map(|container| container.named.id.clone())
        .chain([plan.system.id.clone()])
        .collect();
    let (kept, moved): (Vec<&str>, Vec<&str>) = (facts.outsiders.iter())
        .map(|outsider| outsider.id.as_str())
        .partition(|id| !taken.contains(*id));
    taken.extend(kept.iter().map(|id| (*id).to_owned()));
    let moved: BTreeMap<&str, String> = (moved.into_iter())
        .map(|id| (id, free(&mut taken, id, "service")))
        .collect();
    let free = |id: &str| moved.get(id).cloned().unwrap_or_else(|| id.to_owned());
    let traces = |ids: &[&str]| -> Vec<&'m OutsideTrace> {
        let of = facts
            .outside
            .iter()
            .filter(|trace| ids.contains(&trace.of.as_str()));
        of.collect()
    };
    let mut merged: BTreeMap<&str, usize> = BTreeMap::new();
    let mut outers: Vec<Outer<'m>> = Vec::new();
    for (at, said) in meaning.outside.iter().enumerate() {
        let path = format!("outside[{at}]");
        let mut ids: Vec<&str> = Vec::new();
        for (nth, key) in said.of.iter().enumerate() {
            let known = facts.outsiders.iter().find(|outsider| outsider.key == *key);
            let path = format!("{path}.of[{nth}]");
            let Some(outsider) = known else {
                let keys = facts.outsiders.iter().map(|outsider| outsider.key.as_str());
                let what = "candidate's key of a system outside";
                let told = meaning::unknown(&path, key, what, keys);
                rules.wrong(&said.about(), told);
                continue;
            };
            if role(key) == Some((false, true)) {
                let told = format!(
                    "`{path}` names `{key}`, which `roles` leaves out: draw it or leave it \
                     out, not both"
                );
                rules.wrong(&said.about(), told);
            } else if let Some(first) = merged.insert(outsider.key.as_str(), at) {
                let told = format!(
                    "`{path}` names `{key}`, which `outside[{first}]` has already: a \
                     candidate is one system outside"
                );
                rules.wrong(&said.about(), told);
            } else {
                ids.push(&outsider.id);
            }
        }
        let id = match (&said.id, said.of.as_slice()) {
            (given, [key]) => {
                // A key the facts lack is told above.
                let Some(alone) = ids.first() else {
                    continue;
                };
                let id = free(alone);
                if given.is_some() {
                    let told = format!(
                        "`{path}.id` is given for the one candidate `{key}`, which keeps the \
                         id the rules gave it, `{id}`: an entry of `outside` takes an `id` \
                         only with two or more candidates in `of`, or with none. Its `title` \
                         is what a reader sees, so say its name there, and take the `id` out"
                    );
                    rules.wrong(&id, told);
                }
                id
            }
            (Some(id), _) => id.clone(),
            (None, []) => {
                let told = format!(
                    "`{path}` has no `of` and no `id`: a system outside is candidates of the \
                     facts, in `of`, or one that leaves no trace, with an `id` and either a \
                     `to` or a line of `lines` at that id"
                );
                rules.wrong("", told);
                continue;
            }
            (None, _) => {
                let told = format!(
                    "`{path}.id` is missing: several candidates as one system outside have \
                     an id that says what they are together, as \"card_networks\""
                );
                rules.wrong(&said.about(), told);
                continue;
            }
        };
        let lined = (meaning.lines.iter()).any(|line| line.from == id || line.to == id);
        if said.of.is_empty() && said.to.is_empty() && !lined {
            let told = format!(
                "`{path}` has no `of`, no `to` and no line of `lines` at `{id}`: a system \
                 outside that leaves no trace either calls in, and `to` says which containers \
                 it calls, or is started or called by a container, and a line of `lines` from \
                 that container to it says so, with its `evidence`"
            );
            rules.wrong(&id, told);
        }
        outers.push(Outer {
            id,
            path,
            said: Some(said),
            traces: traces(&ids),
        });
    }
    for outsider in &facts.outsiders {
        let drawn = role(&outsider.key).is_some_and(|(drawn, _)| drawn);
        if drawn && !merged.contains_key(outsider.key.as_str()) {
            outers.push(Outer {
                id: free(&outsider.id),
                path: format!("outside[of {}]", outsider.key),
                said: None,
                traces: traces(&[&outsider.id]),
            });
        }
    }
    outers
}

/// Puts the people the meaning names and the systems outside `outers`
/// on `plan`.
fn around(rules: &mut Rules<'_>, plan: &mut Plan, outers: &[Outer<'_>]) {
    let system = plan.system.title.clone();
    let meaning = rules.meaning;
    for (at, person) in meaning.people.iter().enumerate() {
        let path = format!("people[{at}]");
        let (title, statement) = (person.title.as_ref(), person.statement.as_ref());
        let named = rules.named(
            &path,
            &person.id,
            "person who uses",
            &system,
            title,
            statement,
        );
        plan.around.push(Around {
            named,
            person: true,
            icon: None,
        });
    }
    for outer in outers {
        let title = outer.said.and_then(|said| said.title.as_ref());
        let statement = outer.said.and_then(|said| said.statement.as_ref());
        let what = "system outside";
        let named = rules.named(&outer.path, &outer.id, what, &system, title, statement);
        plan.around.push(Around {
            named,
            person: false,
            icon: outer.said.and_then(|said| said.icon.clone()),
        });
    }
}

/// Who holds each place of `traces` that counts: the folder of the
/// place's package, with the ids of the containers of `plan` its file
/// is the code of, so that a program beside another in one package is
/// its own caller.
fn holding<'t>(
    facts: &Facts,
    plan: &Plan,
    drafts: &[Draft],
    traces: impl Iterator<Item = &'t OutsideTrace>,
) -> Vec<(String, Vec<String>)> {
    let mut seen: BTreeSet<(String, Vec<String>)> = BTreeSet::new();
    for trace in traces {
        let places = trace.places.iter();
        let places = places.filter(|(package, _)| !left_out(&plan.candidates, package));
        for (package, place) in places {
            let file = place
                .rsplit_once(':')
                .map_or(place.as_str(), |(file, _)| file);
            let held = holders(facts, plan, drafts, package, file);
            let ids = held.iter().map(|at| drafts[*at].id.clone());
            seen.insert((package.clone(), ids.collect()));
        }
    }
    seen.into_iter().collect()
}

/// The containers that call the system outside `outer`, each with what
/// the meaning says of its line alone: those the meaning says, each of
/// which reaches one of its traces, or else those whose code the traces
/// are in.
fn callers<'m>(
    rules: &mut Rules<'_>,
    drawn: &Drawn<'_>,
    drafts: &[Draft],
    outer: &Outer<'m>,
) -> Vec<(String, Option<&'m meaning::End>)> {
    let facts = rules.facts;
    let (path, traces) = (&outer.path, &outer.traces);
    let code = drawn.ids(&[End::Container]);
    if let Some(from) = outer.said.and_then(|said| said.from.as_ref()) {
        let mut callers = Vec::new();
        if traces.is_empty() && !from.is_empty() {
            let told = format!(
                "`{path}.from` says who calls `{}`, and `{path}.of` names no candidate with \
                 a trace of it: name the candidates the call is seen in, or draw the line in \
                 `lines`, with the file and line that makes the call as its `evidence`",
                outer.id
            );
            rules.wrong(&outer.id, told);
            return callers;
        }
        let reach =
            |id: &String| (traces.iter()).any(|trace| reaches(facts, drawn.plan, id, trace));
        for (at, end) in from.iter().enumerate() {
            let path = format!("{path}.from[{at}]");
            if let Some((End::Container, id)) = drawn.end(&end.id) {
                if reach(&id) {
                    callers.push((id, Some(end)));
                } else {
                    let reaching: Vec<String> =
                        code.iter().filter(|id| reach(id)).cloned().collect();
                    rules.unreached(&path, &id, &outer.id, "caller", &reaching);
                }
            } else {
                let ids = code.iter().map(String::as_str);
                let told = meaning::unknown(&path, &end.id, "container's id", ids);
                rules.wrong(&outer.id, told);
            }
        }
        return callers;
    }
    // What leaves no trace has its lines from the meaning alone.
    if traces.is_empty() {
        return Vec::new();
    }
    // What only comments and tests name says a caller when nothing else
    // of the system outside does.
    let coded = traces
        .iter()
        .any(|trace| trace.code && !trace.packages.is_empty());
    let counted = traces.iter().filter(|trace| trace.code || !coded);
    let seen = holding(facts, drawn.plan, drafts, counted.copied());
    let callers = rules.using(&format!("{path}.from"), &outer.id, "call", &seen);
    let calls_in = outer.said.is_some_and(|said| !said.to.is_empty());
    if seen.iter().all(|(_, holders)| holders.is_empty()) && !calls_in {
        let told = format!(
            "`{path}.from` is missing, and no trace of `{}` is in a container's code: say \
             which containers call it, in `from`, or which it calls, in `to`, or leave it out \
             in `roles`",
            outer.id
        );
        rules.unsettled(&outer.id, told);
    }
    callers.into_iter().map(|id| (id, None)).collect()
}

/// The container of `plan` that owns the file `file`: the one whose
/// claim says the most of its path.
fn owner<'p>(plan: &'p Plan, file: &str) -> Option<&'p Container> {
    let holds = |path: &&String| *path == "." || *path == file || within(path, file);
    let reach = |path: &String| if path == "." { 0 } else { path.len() + 1 };
    let owned = plan.containers.iter().flat_map(|container| {
        let paths = container.owns.iter().filter(holds);
        paths.map(move |path| (reach(path), container))
    });
    owned.max_by_key(|(reach, _)| *reach).map(|(_, of)| of)
}

/// The file the evidence `evidence` of a line names, as `path` or
/// `path:line`.
///
/// # Errors
///
/// Where it is wrong: a file that is not tracked, or a line it has not.
fn placed<'e>(
    rules: &Rules<'_>,
    evidence: &'e str,
    read: &dyn Fn(&str) -> Option<String>,
) -> Result<&'e str, String> {
    let facts = rules.facts;
    let numbered = |line: &str| !line.is_empty() && line.bytes().all(|c| c.is_ascii_digit());
    let (file, line) = match evidence.rsplit_once(':') {
        Some((file, line)) if numbered(line) => (file, Some(line)),
        _ => (evidence, None),
    };
    if !facts.files.iter().any(|tracked| tracked == file) {
        let nearest = meaning::nearest(file, facts.files.iter().map(String::as_str));
        return Err(format!(
            "names \"{file}\", which is no file of the repository. The nearest are: {}",
            nearest.join(", ")
        ));
    }
    if let Some(line) = line {
        let lines = read(file).map_or(0, |text| text.lines().count());
        let within = line
            .parse::<usize>()
            .is_ok_and(|line| (1..=lines).contains(&line));
        if !within {
            return Err(format!(
                "names line {line} of {file}, which has {lines} lines"
            ));
        }
    }
    Ok(file)
}

/// Where the evidence `evidence` of a line from `from` is wrong: a
/// file that is not tracked, a line it has not, or a file that is none
/// of the caller's, as one of another container.
fn unfounded(
    rules: &Rules<'_>,
    plan: &Plan,
    from: (End, &str),
    evidence: &str,
    read: &dyn Fn(&str) -> Option<String>,
) -> Option<String> {
    let facts = rules.facts;
    let file = match placed(rules, evidence, read) {
        Ok(file) => file,
        Err(wrong) => return Some(wrong),
    };
    let container = plan
        .container(from.1)
        .filter(|_| from.0 == End::Container)?;
    let owner = owner(plan, file);
    if let Some(other) = owner.filter(|owner| owner.named.id != container.named.id) {
        return Some(format!(
            "is {file}, which is the code of the container `{}`, and none of `{}`: the \
             evidence of a line is in a file its starting end owns, or in a library that \
             end ships with, so draw the line from `{0}`, or name the file of `{1}` that \
             starts the exchange",
            other.named.id, from.1
        ));
    }
    let reached = container.code.as_deref().map(|code| reach(facts, code));
    let holder = facts.holder(file).map(|package| &package.dir);
    let reached = reached
        .zip(holder)
        .is_some_and(|(reached, holder)| reached.contains(holder));
    (owner.is_none() && !reached).then(|| {
        format!(
            "is {file}, which is none of the code of `{}`: the evidence of a line is in a \
             file its starting end owns, or in a library that end depends on",
            from.1
        )
    })
}

/// An end of a line of `lines` that is no component the lines are
/// drawn between, told once the parts are known.
pub(crate) struct NoEnd {
    path: String,
    id: String,
    told: String,
}

/// Draws the lines of `plan`: to each store of `kept` from its users,
/// and those the meaning says, each checked against the facts. It
/// answers the ends of `lines` that are none of these components.
#[expect(clippy::too_many_lines, reason = "one kind of line after another")]
pub(crate) fn drawn<'m>(
    rules: &mut Rules<'m>,
    plan: &mut Plan,
    drafts: &[Draft],
    kept: &[Kept],
    read: &dyn Fn(&str) -> Option<String>,
) -> Vec<NoEnd> {
    let mut no_ends: Vec<NoEnd> = Vec::new();
    let outers = outers(rules, plan);
    around(rules, plan, &outers);
    let meaning = rules.meaning;
    let programs = rules.facts.outside.iter();
    for trace in programs.filter(|trace| trace.kind == OutsideKind::Program) {
        let held = holding(rules.facts, plan, drafts, [trace].into_iter());
        let mut ids: Vec<String> = held.into_iter().flat_map(|(_, ids)| ids).collect();
        ids.sort();
        ids.dedup();
        plan.starters.insert(trace.key.clone(), ids);
    }
    let mut drawn = Drawn {
        plan,
        lines: BTreeMap::new(),
        crossed: BTreeMap::new(),
    };
    for store in kept {
        for user in &store.users {
            drawn.line(user, &store.id, None, "reads and writes", None);
        }
    }
    for (at, person) in meaning.people.iter().enumerate() {
        for (nth, uses) in person.uses.iter().enumerate() {
            if let Some((End::Container | End::Outside, to)) = drawn.end(&uses.to) {
                drawn.line(&person.id, &to, uses.purpose.as_ref(), "uses", None);
            } else {
                let ids = drawn.ids(&[End::Container, End::Outside]);
                let path = format!("people[{at}].uses[{nth}].to");
                let what = "container's id, and no id of a system outside";
                let ids = ids.iter().map(String::as_str);
                let told = meaning::unknown(&path, &uses.to, what, ids);
                rules.wrong(&person.id, told);
            }
        }
    }
    for outer in &outers {
        let callers = callers(rules, &drawn, drafts, outer);
        let mut called: Vec<(String, &meaning::End)> = Vec::new();
        for (nth, end) in outer.said.iter().flat_map(|said| &said.to).enumerate() {
            if let Some((End::Container, to)) = drawn.end(&end.id) {
                called.push((to, end));
            } else {
                let ids = drawn.ids(&[End::Container]);
                let ids = ids.iter().map(String::as_str);
                let path = format!("{}.to[{nth}]", outer.path);
                let told = meaning::unknown(&path, &end.id, "container's id", ids);
                rules.wrong(&outer.id, told);
            }
        }
        // What is said of the system outside holds of each of its
        // lines that says nothing else, but that an exchange cannot be
        // taken back, which is one line's to say.
        let shared = outer.said.and_then(|said| said.interface.as_ref());
        let purpose = outer.said.and_then(|said| said.purpose.as_ref());
        let alone = callers.len() + called.len() == 1;
        if shared.is_some_and(|shared| shared.irreversible) && !alone {
            let from = callers.iter().map(|(from, _)| format!("`{from}`"));
            let to = called.iter().map(|(to, _)| format!("`{to}`"));
            let ends: Vec<String> = from.chain(to).collect();
            let told = format!(
                "`{}.interface.irreversible` is said of all the lines of `{}`, which are with \
                 {}: say which caller's exchange cannot be taken back, as {{ \"id\": \"<container \
                 id>\", \"irreversible\": true }} in place of its id in `from` or `to`, and \
                 take it out of `interface`. Reading, cloning or listing takes nothing back",
                outer.path,
                outer.id,
                ends.join(", ")
            );
            rules.wrong(&outer.id, told);
        }
        let crossing = |end| Crossing::of(shared, end, alone);
        let meant = |end: Option<&'m meaning::End>| -> Option<&'m String> {
            let own = end.and_then(|end| end.purpose.as_ref());
            own.or(purpose)
        };
        for (from, end) in callers {
            drawn.line(&from, &outer.id, meant(end), "calls", Some(crossing(end)));
        }
        for (to, end) in called {
            let end = Some(end);
            drawn.line(&outer.id, &to, meant(end), "calls", Some(crossing(end)));
        }
        if outer.said.is_some_and(|said| said.of.is_empty()) {
            rules.notes.push(format!(
                "`{}` leaves no trace in the files: it is drawn on your word",
                outer.id
            ));
        }
    }
    for (at, line) in meaning.lines.iter().enumerate() {
        let path = format!("lines[{at}]");
        let all = [End::Container, End::Store, End::Person, End::Outside];
        let mut end = |field: &str, id: &str| {
            let found = drawn.end(id);
            if found.is_none() {
                let ids = drawn.ids(&all);
                let ids = ids.iter().map(String::as_str);
                let path = format!("{path}.{field}");
                let told = meaning::unknown(&path, id, "component's id", ids);
                let id = id.to_owned();
                no_ends.push(NoEnd { path, id, told });
            }
            found
        };
        let (Some((from_end, from)), Some((to_end, to))) =
            (end("from", &line.from), end("to", &line.to))
        else {
            continue;
        };
        let made = drawn.lines.contains_key(&(from.clone(), to.clone()));
        let starts = matches!(from_end, End::Container | End::Store);
        if !made && (!starts || to_end == End::Person || from == to) {
            let told = format!(
                "`{path}` is from `{from}` to `{to}`: a line of `lines` starts at a container \
                 or a store and ends at another component. A person's lines are in \
                 `people[].uses`, and a call from outside is that system's `to`"
            );
            rules.wrong(&from, told);
            continue;
        }
        match &line.evidence {
            Some(evidence) => {
                let wrong = unfounded(rules, drawn.plan, (from_end, &from), evidence, read);
                if let Some(wrong) = wrong {
                    rules.wrong(&from, format!("`{path}.evidence` {wrong}"));
                    continue;
                }
            }
            None if !made => {
                let told = format!(
                    "`{path}.evidence` is missing: a line the facts do not give is drawn for \
                     an exchange found in the code, so name the file that makes it, as \
                     \"path\" or \"path:line\""
                );
                rules.wrong(&from, told);
                continue;
            }
            None => {}
        }
        let crossing =
            from_end == End::Container && matches!(to_end, End::Container | End::Outside);
        let word = if from_end == End::Store {
            "delivers to"
        } else {
            "calls"
        };
        let crossing = crossing.then(|| Crossing {
            said: [line.interface.as_ref(), None],
            irreversible: line
                .interface
                .as_ref()
                .is_some_and(|said| said.irreversible),
        });
        drawn.line(&from, &to, line.purpose.as_ref(), word, crossing);
    }
    let mut interfaces = drawn.interfaces();
    interfaces.sort_by(|one, other| one.named.id.cmp(&other.named.id));
    plan.lines = drawn.lines.into_values().collect();
    plan.interfaces = interfaces;
    no_ends
}

/// Draws the lines between the parts of each container, and of each
/// library that is a box, of `plan`: one from the deepest part that
/// owns a file to the deepest that owns what the file imports, but
/// where one of the two is inside the other. What the container or the
/// library owns itself, as its entry points, is no end of a line.
pub(crate) fn parted(rules: &Rules<'_>, plan: &mut Plan) {
    let owners = Owners::of(plan);
    let mut between: BTreeSet<(&str, &str)> = BTreeSet::new();
    for reference in &rules.facts.references {
        let from = owners.part(&reference.from);
        let to = owners.part(&reference.to);
        if let (Some(from), Some(to)) = (from, to)
            && owners.apart(from, to).is_some()
        {
            between.insert((from, to));
        }
    }
    let line = |(from, to): (&str, &str)| Line {
        from: from.to_owned(),
        to: to.to_owned(),
        purpose: format!("{} uses {}.", plan.title(from), plan.title(to)),
        via: None,
    };
    let lines: Vec<Line> = between.into_iter().map(line).collect();
    plan.lines.extend(lines);
}

/// Draws the lines of `uses` of the meaning on `plan`: each from a part
/// to another under the same container or library, or to a library
/// that is a box, with evidence in a file the part owns. A line the
/// rules drew already takes the purpose said. It tells the ends of
/// `lines`, `no_ends`, that are no component: one that is a part is
/// said in `uses`.
#[expect(
    clippy::too_many_lines,
    reason = "one check of a line after another, each with its sentence"
)]
pub(crate) fn used(
    rules: &mut Rules<'_>,
    plan: &mut Plan,
    no_ends: Vec<NoEnd>,
    read: &dyn Fn(&str) -> Option<String>,
) {
    let meaning = rules.meaning;
    let owners = Owners::of(plan);
    for NoEnd { path, id, told } in no_ends {
        if owners.known(&id).is_some() {
            let told = format!(
                "`{path}` names `{id}`, which is a part: a line of `lines` is between \
                 containers, stores and what is around the system. A line between parts that \
                 the scan did not see is said in `uses`, with its `evidence`"
            );
            rules.wrong(&id, told);
        } else {
            rules.wrong("", told);
        }
    }
    let library = |id: &str| plan.libraries.iter().find(|one| one.named.id == id);
    let mut said: Vec<(&str, &str, Option<&String>)> = Vec::new();
    for (at, uses) in meaning.uses.iter().enumerate() {
        let path = format!("uses[{at}]");
        let Some(from) = owners.known(&uses.from) else {
            let told = meaning::unknown(
                &format!("{path}.from"),
                &uses.from,
                "part's id",
                owners.ids(),
            );
            rules.wrong("", told);
            continue;
        };
        let top = owners.outwards(from).last().unwrap_or(from);
        let to = match (owners.known(&uses.to), library(&uses.to)) {
            (Some(to), _) => {
                let tops = (top, owners.outwards(to).last().unwrap_or(to));
                if tops.0 != tops.1 {
                    let told = format!(
                        "`{path}` is from `{from}`, a part of `{}`, to `{to}`, a part of \
                         `{}`: a line of `uses` is between two parts of one container or of \
                         one library. Between two containers it is a line of `lines`, from \
                         the one container to the other",
                        tops.0, tops.1
                    );
                    rules.wrong(from, told);
                    continue;
                }
                if owners.apart(from, to).is_none() {
                    let told = format!(
                        "`{path}` is from `{from}` to `{to}`, and one of the two is the other \
                         or inside it: a part uses what it is inside of with no line. Name \
                         the two parts that are apart, each the deepest that owns the code"
                    );
                    rules.wrong(from, told);
                    continue;
                }
                to
            }
            (None, Some(to)) if library(top).is_none() => to.named.id.as_str(),
            (None, Some(to)) => {
                let told = format!(
                    "`{path}` is from `{from}`, a part of the library `{top}`, to the library \
                     `{}`: a part of a container uses a library that is a box, and a library \
                     uses another as a whole, which the rules draw from its imports",
                    to.named.id
                );
                rules.wrong(from, told);
                continue;
            }
            (None, None) => {
                let libraries = plan.libraries.iter().map(|one| one.named.id.as_str());
                let what = "part's id, and no id of a library that is a box";
                let ids = owners.ids().chain(libraries);
                let told = meaning::unknown(&format!("{path}.to"), &uses.to, what, ids);
                rules.wrong(from, told);
                continue;
            }
        };
        let Some(evidence) = &uses.evidence else {
            let told = format!(
                "`{path}.evidence` is missing: a line of `uses` is drawn for a use found in \
                 the code, so name the file of `{from}` that makes it, as \"path\" or \
                 \"path:line\""
            );
            rules.wrong(from, told);
            continue;
        };
        let file = match placed(rules, evidence, read) {
            Ok(file) => file,
            Err(wrong) => {
                rules.wrong(from, format!("`{path}.evidence` {wrong}"));
                continue;
            }
        };
        let owner = owners.part(file);
        if !owner.is_some_and(|owner| owners.outwards(owner).any(|at| at == from)) {
            let whose = owner.map_or_else(
                || "no part's".to_owned(),
                |owner| format!("the code of the part `{owner}`"),
            );
            let told = format!(
                "`{path}.evidence` is {file}, which is {whose}, and none of `{from}`: the \
                 evidence of a line is in a file its starting end owns, so draw the line from \
                 the part that owns the file, or name the file of `{from}` that makes the use"
            );
            rules.wrong(from, told);
            continue;
        }
        said.push((from, to, uses.purpose.as_ref()));
    }
    let mut lines: Vec<(Line, bool)> = Vec::new();
    for (from, to, purpose) in said {
        let made = format!("{} uses {}.", plan.title(from), plan.title(to));
        let line = Line {
            from: from.to_owned(),
            to: to.to_owned(),
            purpose: purpose.cloned().unwrap_or(made),
            via: None,
        };
        lines.push((line, purpose.is_some()));
    }
    for (line, purposed) in lines {
        let ends = |one: &&mut Line| one.from == line.from && one.to == line.to;
        match plan.lines.iter_mut().find(ends) {
            Some(drawn) if purposed => drawn.purpose = line.purpose,
            Some(_) => {}
            None => plan.lines.push(line),
        }
    }
}

/// Draws the lines to each library of `plan` that is a box: one from
/// the deepest part of a container that owns a file that imports the
/// library's, which is what puts the library inside that container, and
/// one from another such library that does. A line of `uses` from a
/// part to the library puts it inside that container as well. A library
/// no part uses would be on the map nowhere, which is told as wrong
/// with the meaning.
pub(crate) fn shared(rules: &mut Rules<'_>, plan: &mut Plan) {
    let holds = |own: &String, path: &str| own == "." || own == path || within(own, path);
    let library_of = |path: &str| {
        let owning = plan.libraries.iter().filter_map(|library| {
            let owns = library.owns.iter().filter(|own| holds(own, path));
            Some((owns.map(String::len).max()?, library))
        });
        owning
            .max_by_key(|(longest, _)| *longest)
            .map(|(_, library)| library)
    };
    let owners = Owners::of(plan);
    let mut between: BTreeSet<(&str, &str)> = BTreeSet::new();
    let mut held: BTreeSet<&str> = BTreeSet::new();
    for library in &plan.libraries {
        let id = library.named.id.as_str();
        let said = |line: &Line| line.to == id && owners.known(&line.from).is_some();
        if plan.lines.iter().any(said) {
            held.insert(id);
        }
    }
    for reference in &rules.facts.references {
        let Some(to) = library_of(&reference.to) else {
            continue;
        };
        let to = to.named.id.as_str();
        let from = match library_of(&reference.from) {
            Some(from) => from.named.id.as_str(),
            None => match owners.part(&reference.from) {
                Some(part) => {
                    held.insert(to);
                    part
                }
                None => continue,
            },
        };
        if from != to {
            between.insert((from, to));
        }
    }
    between.retain(|(from, to)| {
        let drawn = |line: &Line| line.from == *from && line.to == *to;
        !plan.lines.iter().any(drawn)
    });
    let unheld = plan.libraries.iter();
    let unheld = unheld.filter(|library| !held.contains(library.named.id.as_str()));
    let unheld: Vec<(String, String)> = unheld
        .map(|library| (library.named.id.clone(), library.key.clone()))
        .collect();
    let line = |(from, to): (&str, &str)| Line {
        from: from.to_owned(),
        to: to.to_owned(),
        purpose: format!("{} uses {}.", plan.title(from), plan.title(to)),
        via: None,
    };
    let lines: Vec<Line> = between.into_iter().map(line).collect();
    for (id, key) in unheld {
        let told = format!(
            "`roles` says `{key}` a \"shared_library\", and no part of a container imports \
             it: a library is drawn inside a container that has parts, by the parts that use \
             it. Name a container that links it in `split`, which gives that container parts, \
             or say \"library\" of it, which leaves its code the system's"
        );
        rules.wrong(&id, told);
    }
    plan.lines.extend(lines);
}

/// Tells each container, person and system outside of `plan` that no
/// line starts or ends at.
pub(crate) fn lonely(rules: &mut Rules<'_>, plan: &Plan) {
    let ends: BTreeSet<&str> = (plan.lines.iter())
        .flat_map(|line| [line.from.as_str(), line.to.as_str()])
        .collect();
    let containers = plan.containers.iter().map(|one| {
        let what = if one.store.is_some() {
            "store"
        } else {
            "container"
        };
        (&one.named, what)
    });
    let around = plan.around.iter().map(|one| {
        (
            &one.named,
            if one.person {
                "person"
            } else {
                "system outside"
            },
        )
    });
    for (named, what) in containers.chain(around) {
        if ends.contains(named.id.as_str()) {
            continue;
        }
        let told = format!(
            "the {what} `{}` has no line: say who uses it or what it uses, in `people`, \
             `outside`, `lines` or a store's `used_by`, or say in `roles` that it is no box",
            named.id
        );
        rules.unsettled(&named.id, told);
    }
}
