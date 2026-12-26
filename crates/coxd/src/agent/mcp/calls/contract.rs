//! `show_contract`: shows the human a contract of the project on the
//! stage, at an item, a situation or a cell, and tells the agent what
//! the page says there, as [`crate::contract`] worked it out, so that
//! the two talk of the same picture. A contract that does not read is
//! shown with its problems, which the agent is told with how a contract
//! is written.

mod attention;

use std::fmt::Write as _;
use std::path::Path;
use std::time::Duration;

use serde_json::{Value, json};
use tokio::sync::mpsc::UnboundedSender;
use tokio::sync::oneshot;

use super::ask;
use crate::agent::mcp::{ChatRequest, ToolRequest};
use crate::contract::{
    Answer, At, Baseline, By, Cell, Contract, Decided, Does, EvidenceIs, Exit, Finding, Fresh,
    Invariant, ItemKind, MapIs, MapNote, Met, Mutation, Outcome, Owed, PathDrawn, Proof, Record,
    Row, Rule, Shown, Told, When,
};
use crate::contract::{FORMAT, Kind, MODEL_FORMAT};
use crate::trace::{Judged, Stands};
use crate::workflow;

pub(super) const SHOW_CONTRACT: &str = "show_contract";

/// The prompt that has the agent make a contract with the human, as the
/// agent's client offers it, as a slash command; its text is
/// [`workflow::CONTRACT_MAKE`], with `{name}` and `{about}` for its
/// arguments.
pub(super) const MAKE_CONTRACT: &str = "make_contract";
const TO_SETTLE: &str = "for us to settle together";

/// The prompt `make_contract`, as `prompts/list` lists it.
pub(super) fn prompt() -> Value {
    json!({
        "name": MAKE_CONTRACT,
        "title": "Make a contract of the project",
        "description": "Has the agent survey the map, the code and the contracts there are, \
            settle with you what is promised of which objects, write a Quint model and the \
            contract that ties it to the code, and check both with you.",
        "arguments": [
            {
                "name": "name",
                "description": "The contract's name, its folder in `contracts`; settled with \
                    you when not given.",
            },
            {
                "name": "about",
                "description": "What it is to promise, and where to start from, as \"an \
                    order is placed once however often it is sent; draw it out of the code \
                    there is\"; settled with you when not given.",
            },
        ],
    })
}

/// The prompt `make_contract`, as `prompts/get` answers it, with its
/// `arguments` filled in, and the form of a contract of properties
/// after it.
pub(super) fn make_contract(arguments: &Value) -> Result<Value, String> {
    make_contract_in(Some(crate::settings::workflow().as_path()), arguments)
}

/// As [`make_contract`], with the human's workflow in `workflow`.
pub(super) fn make_contract_in(
    workflow: Option<&Path>,
    arguments: &Value,
) -> Result<Value, String> {
    let name = super::argument(arguments, "name", "")?;
    let about = super::argument(arguments, "about", TO_SETTLE)?;
    let description = if name.is_empty() {
        "Make a contract of the project".to_owned()
    } else {
        format!("Make the contract `{name}` of the project")
    };
    let named = if name.is_empty() {
        TO_SETTLE.to_owned()
    } else {
        format!("`{name}`")
    };
    let text = workflow::CONTRACT_MAKE.say_in(workflow, &[("name", &named), ("about", about)]);
    Ok(json!({
        "description": description,
        "messages": [{
            "role": "user",
            "content": { "type": "text", "text": format!("{text}\n\n{MODEL_FORMAT}") },
        }],
    }))
}

/// How long the agent waits for a map the contract wants to be drawn:
/// what the map says of its states' writers is then in the answer.
const MAP_PATIENCE: Duration = Duration::from_secs(20);

/// How many situations with undecided cells, and how many records of a
/// kind, the agent is told: the page shows the rest.
const TOLD: usize = 12;

pub(super) fn tool() -> Value {
    json!({
        "name": SHOW_CONTRACT,
        "description": "Shows the human a contract of the project on a tab of the stage: what \
            each operation, retry, cancel and fault of a resource is to do in every situation \
            (a state of the resource, and what the party that asks can tell of it), as a \
            matrix whose undecided cells show; the ways out of unknown outcomes and their \
            deadlines; the invariants; the mutations; and what the evidence says of each, \
            with each verdict counted apart, what is unverified, and what is stale against \
            Git. A contract is a folder of `contracts` in the project's folder or a \
            repository's: `contracts/<name>/contract.json`, which you draft with the human, \
            its runs in `runs/` with what `check_contract` found of each beside it, and the \
            results of its mutations in `evidence.json`. A contract of a \
            verification pattern has no matrix: it says what its operation is to keep, the \
            switches of the mechanism that keeps it, and what each rests on in the code, and \
            `check_contract` with `model` tries it on the pattern's model. Any contract may have \
            a Quint model of its own, shown beside the code it stands for. Answers what the page says: first \
            what needs attention, the worst first, or that nothing does; for a pattern's \
            contract, how each property stands in each scenario, why, and what to change; then \
            the counts, the undecided cells of the situations the rules reach, the targets no \
            record is of, the unknown \
            situations with no way out or no deadline, the drift from the Map, and what is \
            at the place shown; for a contract that does not read, its problems and how one \
            is written, which a name the project has no contract of answers too.",
        "inputSchema": {
            "type": "object",
            "properties": {
                "contract": {
                    "type": "string",
                    "description": "The contract's name: its folder's in `contracts`, after its \
                        repository's name and `/` for a repository's, as `shop/order`.",
                },
                "at": {
                    "type": "string",
                    "description": "Where to open it: the id of a rule, an invariant, a way \
                        out or a mutation, a situation as `state/view`, or a cell as \
                        `state/view/event`. Its top when not given.",
                },
            },
            "required": ["contract"],
        },
    })
}

/// Reads the contract `arguments` name, asks the stage to show it where
/// they say, and answers what is there; an error, with nothing shown,
/// for a name there is no contract of or a place it does not have. A
/// contract that waits for a map has the chat's maps draw it, and is
/// read again once that is done, or after [`MAP_PATIENCE`].
pub(super) async fn show_contract(
    arguments: &Value,
    cwd: &Path,
    requests: &UnboundedSender<ToolRequest>,
    chats: &UnboundedSender<ChatRequest>,
) -> Result<String, String> {
    let kept_in = crate::map::writers::folder();
    shown_in(arguments, cwd, requests, chats, kept_in.as_deref()).await
}

/// [`show_contract`], with the folder who writes the maps' states is
/// kept in (see [`crate::contract::told_in`]).
async fn shown_in(
    arguments: &Value,
    cwd: &Path,
    requests: &UnboundedSender<ToolRequest>,
    chats: &UnboundedSender<ChatRequest>,
    kept_in: Option<&Path>,
) -> Result<String, String> {
    let asked = arguments
        .get("contract")
        .and_then(Value::as_str)
        .ok_or("contract is required: a contract's name, as a string")?
        .to_owned();
    let at = match arguments.get("at") {
        None | Some(Value::Null) => None,
        Some(Value::String(at)) => Some(at.clone()),
        Some(_) => return Err(format!("at is to be a string: {AT_TAKES}")),
    };
    let mut answer = read(cwd, &asked, kept_in).await?;
    if let Some(map) = answer.map_wanted.take() {
        let (drawn, waited) = oneshot::channel();
        let asking = chats.send(ChatRequest::Map {
            folder: cwd.to_owned(),
            name: Some(map),
            answer: drawn,
        });
        if asking.is_ok() {
            // Whatever the map answers, what it kept is read below.
            let _ = tokio::time::timeout(MAP_PATIENCE, waited).await;
            answer = read(cwd, &asked, kept_in).await?;
        }
    }
    match answer.told {
        Told::Missing { name, names } if names.is_empty() => Err(format!(
            "the project has no contracts yet, so none named {name}. {FORMAT}"
        )),
        Told::Missing { name, names } => Err(format!(
            "the project has no contract {name}; its contracts are: {}",
            names.join(", ")
        )),
        // Only a page that gives the tag it has is told so.
        Told::Same { .. } => Err("the contract could not be read".to_owned()),
        Told::Invalid {
            name,
            file,
            problems,
            ..
        } => {
            ask(
                requests,
                ToolRequest::ShowContract {
                    contract: name.clone(),
                    at: None,
                },
            )?;
            let mut text = format!(
                "The contract `{name}` ({file}) does not read. The stage shows the human these \
                 problems in its place:"
            );
            for problem in problems {
                let _ = write!(text, "\n- {problem}");
            }
            if file.ends_with(crate::ael::AEL) {
                let _ = write!(
                    text,
                    "\n\nThe repository declares it in its AEL specification: a \
                     `cox.QuintContract` in `.cox/`, with the `cox.QuintCheck` of each of its \
                     invariants, as the schemas of the package `cox` say them (in `.ael/cox/`, \
                     by `.ael/ext/cox.k`, when it has no `.cox/kcl.mod`). Fix it there: \
                     a `contract.json` written for it would be read in its place. {}",
                    super::map::ael_told(cwd)
                );
            } else {
                let _ = write!(text, "\n\n{FORMAT}");
            }
            Ok(text)
        }
        Told::Drawn {
            name,
            file,
            evidence,
            contract,
            ..
        } => {
            let shown = match &at {
                None => None,
                Some(at) => Some(
                    contract
                        .at(at)
                        .ok_or_else(|| no_such(&name, &contract, at))?,
                ),
            };
            ask(
                requests,
                ToolRequest::ShowContract {
                    contract: name.clone(),
                    at: at.clone(),
                },
            )?;
            let files = Files {
                name: &name,
                file: &file,
                evidence: evidence.as_deref(),
            };
            Ok(told_at(&files, &contract, at.as_deref().zip(shown)))
        }
    }
}

/// What `at` takes.
const AT_TAKES: &str = "the id of a rule, an invariant, a way out or a mutation, a situation as \
    `state/view`, or a cell as `state/view/event`";

async fn read(cwd: &Path, asked: &str, kept_in: Option<&Path>) -> Result<Answer, String> {
    let (folder, asked) = (cwd.to_owned(), asked.to_owned());
    let kept_in = kept_in.map(Path::to_owned);
    tokio::task::spawn_blocking(move || {
        crate::contract::told_in(&folder, &asked, None, kept_in.as_deref())
    })
    .await
    .map_err(|error| format!("the contract could not be read: {error}"))
}

/// That the contract `name` has nothing at `at`, with what it has.
fn no_such(name: &str, contract: &Contract, at: &str) -> String {
    let matrix = &contract.matrix;
    let ids = |named: &[crate::contract::Named]| {
        named
            .iter()
            .map(|named| named.id.as_str())
            .collect::<Vec<_>>()
            .join(", ")
    };
    let events: Vec<&str> = matrix
        .events
        .iter()
        .map(|event| event.id.as_str())
        .collect();
    let has = format!(
        "the contract {name} has nothing at `{at}`: at takes {AT_TAKES}. Its ids are: {}",
        contract.ids().join(", ")
    );
    if matrix.events.is_empty() {
        return has;
    }
    format!(
        "{has}. Its states are: {}; its views: {}; its events: {}",
        ids(&matrix.states),
        ids(&matrix.views),
        events.join(", "),
    )
}

/// A contract's name and its files, from the project's folder.
struct Files<'t> {
    name: &'t str,
    file: &'t str,
    evidence: Option<&'t str>,
}

/// What the agent is told of `contract`, shown at `at`, as it wrote it
/// and what it names: what needs attention, how each property of a
/// pattern's contract stands, the counts, each verdict apart, what is at
/// `at`, then what the page marks, each kind at most [`TOLD`]: the undecided cells of the situations the rules reach, the
/// unknown situations with no way out or no deadline, the records that
/// do not say conformant, the stale ones, the mutations that survived
/// or were not run, and the drift.
fn told_at(files: &Files<'_>, contract: &Contract, at: Option<(&str, Shown<'_>)>) -> String {
    let Files {
        name,
        file,
        evidence,
    } = files;
    let beside = evidence.map_or_else(
        || "no evidence file".to_owned(),
        |evidence| format!("evidence {evidence}"),
    );
    let place = at.as_ref().map_or_else(
        || "its top".to_owned(),
        |(at, shown)| match shown {
            Shown::Rule(_) => format!("the rule {at}"),
            Shown::Invariant(_) => format!("the invariant {at}"),
            Shown::Path(_) => format!("the way out {at}"),
            Shown::Mutation(_) => format!("the mutation {at}"),
            Shown::Situation(_) => format!("the situation {at}"),
            Shown::Cell { .. } => format!("the cell {at}"),
        },
    );
    let mut text = format!(
        "Shown the contract `{name}` ({file}, {beside}) at {place}.\n{}",
        contract.title
    );
    if let Some(about) = &contract.about {
        let _ = write!(text, ": {about}");
    }
    let _ = write!(text, "\n\n{}", attention::attention(contract));
    if let Some(pattern) = &contract.pattern {
        let _ = write!(text, "\n\n{}", attention::properties(pattern));
    }
    let _ = write!(text, "\n\n{}", counts(contract));
    if let Some((_, shown)) = &at {
        let _ = write!(text, "\n\n{}", at_shown(contract, shown));
    }
    let marked = marked(contract);
    if !marked.is_empty() {
        let _ = write!(text, "\n\n{marked}");
    }
    text
}

/// The cells of the matrix, by what decides them.
fn matrix_counts(contract: &Contract) -> String {
    let summary = &contract.summary;
    let matrix = &contract.matrix;
    let cells = summary.cells;
    let reach = if summary.situations.started {
        let start: Vec<String> = matrix.start.iter().map(situation).collect();
        format!(
            "{} of them in the {} the rules reach from {}",
            cells.undecided_reached,
            counted(summary.situations.reached, "situation"),
            start.join(", ")
        )
    } else {
        "and with no `start` said, every situation counts as reached".to_owned()
    };
    let mut text = format!(
        "Matrix: {} × {} × {} = {}: {} decided, {} impossible, {} undecided, {reach}.",
        counted(matrix.states.len(), "state"),
        counted(matrix.views.len(), "view"),
        counted(matrix.events.len(), "event"),
        counted(cells.all, "cell"),
        cells.decided,
        cells.impossible,
        cells.undecided,
    );
    if cells.undecided_met > 0 {
        let _ = write!(
            text,
            " A checked trace met {} of the undecided: {}.",
            cells.undecided_met,
            met_cells(contract).join(", ")
        );
    }
    text
}

/// The counts: the matrix, if it has one, the evidence with each verdict
/// apart, what freshness is told against, the mutations, the unknown
/// situations and the drift.
fn counts(contract: &Contract) -> String {
    let summary = &contract.summary;
    let tabled = !contract.matrix.events.is_empty();
    let mut text = if tabled {
        format!("{}\n", matrix_counts(contract))
    } else {
        String::new()
    };
    let _ = write!(text, "{}", evidence_counts(contract));
    let _ = write!(text, "\n{}", freshness(contract));
    if !contract.mutations.is_empty() {
        let _ = match summary.mutations {
            Some(ran) => write!(
                text,
                "\nMutations: {} killed, {} survived, {} not run{}.",
                ran.killed,
                ran.survived,
                ran.not_run,
                aged(ran.stale, ran.freshness_unknown, "result")
            ),
            None => write!(text, "\nMutations: how they ended is not known."),
        };
    }
    if tabled {
        let _ = write!(text, "\n{}", unknowns(contract));
    }
    if let Some(map) = &contract.map {
        let _ = write!(text, "\n{}", map_said(map, summary.drift));
    }
    text
}

/// The undecided cells a checked trace met, as `at` takes them.
fn met_cells(contract: &Contract) -> Vec<String> {
    let matrix = &contract.matrix;
    let cells = matrix.rows.iter().flat_map(|row| {
        let cells = row.cells.iter().zip(&matrix.events);
        cells.filter_map(move |(cell, event)| match cell {
            Cell::Undecided { met } if !met.is_empty() => {
                Some(format!("{}/{}/{}", row.state, row.view, event.id))
            }
            _ => None,
        })
    });
    cells.collect()
}

/// The requests of traces their checks found to be an undecided cell,
/// each with its trace, its step and what the check says of it.
fn met_said(met: &[Met]) -> String {
    let mut text = String::new();
    for met in met {
        let step = met
            .step
            .map_or_else(String::new, |step| format!(" at step {step}"));
        let stands = match &met.stands {
            Stands::Current => "",
            Stands::Stale { .. } => " (its check is out of date)",
            Stands::Unknown { .. } => " (whether its check still stands is not known)",
        };
        let _ = write!(
            text,
            "\nThe trace {}{step} met it{stands}: {}.",
            met.trace.text, met.says
        );
    }
    text
}

fn evidence_counts(contract: &Contract) -> String {
    let summary = &contract.summary;
    let note = &contract.evidence;
    let targets = format!(
        "{} (rules that expect something, invariants and ways out)",
        counted(summary.targets, "target")
    );
    let mut text = match (note.is, summary.records, summary.unverified) {
        (EvidenceIs::Absent, ..) => {
            format!("Evidence: there is no evidence file, so all of the {targets} are unverified.")
        }
        (_, Some(records), Some(unverified)) => format!(
            "Evidence of {targets}, counted by record, never folded to one verdict: {} \
             conformant, {} non-conformant, {} inconclusive; {} unverified, with no \
             record{}.",
            records.conformant,
            records.non_conformant,
            records.inconclusive,
            counted(unverified, "target"),
            aged(records.stale, records.freshness_unknown, "record")
        ),
        _ => format!(
            "Evidence: the evidence file does not read, so what is verified of the {targets} is \
             not known, which is not unverified."
        ),
    };
    for problem in note.problems.iter().take(TOLD) {
        let _ = write!(text, "\n- evidence problem: {problem}");
    }
    if !note.orphans.is_empty() {
        let orphans: Vec<String> = note
            .orphans
            .iter()
            .take(TOLD)
            .map(|orphan| format!("records[{}] for {}", orphan.index, orphan.id))
            .collect();
        let _ = write!(
            text,
            "\n- {} for an id the contract has none of, so counted nowhere: {}",
            counted(note.orphans.len(), "record"),
            orphans.join(", ")
        );
    }
    text
}

/// `, N stale, M of freshness unknown`, what there is of it.
fn aged(stale: usize, unknown: usize, what: &str) -> String {
    let mut said = String::new();
    if stale > 0 {
        let _ = write!(said, "; {} stale", counted(stale, what));
    }
    if unknown > 0 {
        let _ = write!(said, "; {} of freshness unknown", counted(unknown, what));
    }
    said
}

fn freshness(contract: &Contract) -> String {
    let note = &contract.freshness;
    if let Some(why) = &note.unknown {
        return format!("Freshness is not told: {why}.");
    }
    let against = match (&note.repository, &note.head) {
        (Some(repository), Some(head)) => format!("{repository} at {}", short(head)),
        (Some(repository), None) => repository.clone(),
        (None, Some(head)) => format!("the project's folder at {}", short(head)),
        (None, None) => "the project's folder".to_owned(),
    };
    let watching = if note.watched.is_empty() {
        "watching nothing".to_owned()
    } else {
        format!("watching {}", note.watched.join(", "))
    };
    let outside = if note.outside.is_empty() {
        String::new()
    } else {
        format!(
            "; outside that checkout, so not watched: {}",
            note.outside.join(", ")
        )
    };
    let misplaced = if note.misplaced.is_empty() {
        String::new()
    } else {
        let all: Vec<String> = note
            .misplaced
            .iter()
            .map(|path| format!("{} (write {})", path.written, path.write))
            .collect();
        format!(
            "; written from the repository's top, so not read: {}",
            all.join(", ")
        )
    };
    format!("Freshness is told against {against}, {watching}{outside}{misplaced}.")
}

fn short(commit: &str) -> &str {
    commit.get(..8).unwrap_or(commit)
}

/// The unknown situations the rules reach, and those of them with no
/// way out, or none within a deadline.
fn unknowns(contract: &Contract) -> String {
    let counts = contract.summary.unknowns;
    let reached: Vec<_> = contract
        .recovery
        .unknowns
        .iter()
        .filter(|unknown| unknown.reached)
        .collect();
    let mut text = if counts.reached == 0 {
        "Unknown situations the rules reach: none.".to_owned()
    } else if counts.out == counts.reached {
        let soonest = reached
            .iter()
            .filter_map(|unknown| match &unknown.exit {
                Exit::Out { by, soonest } => Some(format!(
                    "{}/{} by {by} within {soonest}",
                    unknown.state, unknown.view
                )),
                _ => None,
            })
            .collect::<Vec<_>>()
            .join("; ");
        format!(
            "Unknown situations the rules reach: {}, each with a way out within a deadline \
             ({soonest}).",
            counts.reached
        )
    } else {
        format!(
            "Unknown situations the rules reach: {}; {} with no way out, {} with a way out but \
             no deadline:",
            counts.reached, counts.no_way_out, counts.no_deadline
        )
    };
    for unknown in &reached {
        let at = format!("{}/{}", unknown.state, unknown.view);
        match &unknown.exit {
            Exit::Out { .. } => {}
            Exit::NoDeadline { by } => {
                let _ = write!(
                    text,
                    "\n- {at}: a way out with no deadline, by {}{}",
                    by.join(", "),
                    if contract.pattern.is_some() {
                        ", as the pattern says on purpose"
                    } else {
                        ""
                    }
                );
            }
            Exit::None if unknown.ways.is_empty() => {
                let _ = write!(text, "\n- {at}: no way out: no way out is from it");
            }
            Exit::None => {
                let ways: Vec<String> = unknown
                    .ways
                    .iter()
                    .map(|way| way_said(&way.path, &way.does))
                    .collect();
                let _ = write!(text, "\n- {at}: no way out: {}", ways.join("; "));
            }
        }
    }
    if contract.summary.paths_no_deadline > 0 {
        let paths: Vec<&str> = contract
            .recovery
            .paths
            .iter()
            .filter(|path| path.within.is_none())
            .map(|path| path.id.as_str())
            .collect();
        let _ = write!(
            text,
            "\nWays out that say no deadline: {}.",
            paths.join(", ")
        );
    }
    text
}

/// What the way out `path` does from one unknown situation.
fn way_said(path: &str, does: &Does) -> String {
    match does {
        Does::Out {
            within,
            through,
            to,
        } => {
            let to = to.as_ref().map_or_else(
                || "to a person".to_owned(),
                |to| format!("to {}", situation(to)),
            );
            let through = if through.is_empty() {
                String::new()
            } else {
                format!(" through {}", through.join(", "))
            };
            let within = within.as_ref().map_or_else(
                || "with no deadline".to_owned(),
                |within| format!("within {within}"),
            );
            format!("{path} leads out {to}{through}, {within}")
        }
        Does::Undecided { event } => {
            format!("{path} takes {event}, which no rule decides here")
        }
        Does::Impossible { rule } => {
            format!("{path} takes an event the rule {rule} says cannot happen here")
        }
        Does::StaysUnknown { rule, to } => format!(
            "{path} leads through {rule} to {}, as unknown, with no way out",
            situation(to)
        ),
    }
}

/// What the Map says of the states the contract names, and the count of
/// their drift.
fn map_said(map: &MapNote, drift: Option<usize>) -> String {
    let name = &map.name;
    let mut text = match map.is {
        MapIs::Current => match drift {
            Some(0) | None => format!("Drift: none, on the map {name}."),
            Some(drift) => format!("Drift: {drift}, on the map {name}."),
        },
        MapIs::Wanted => format!(
            "Drift is not told: the map {name} is not drawn of the code as it is yet. Cox was \
             asked to draw it; show the contract again for the drift."
        ),
        MapIs::Behind => format!(
            "Drift: {}, on the map {name}, which is drawn of another commit than the \
             contract's checkout has: the writers are that commit's.",
            drift.map_or_else(|| "not told".to_owned(), |drift| drift.to_string())
        ),
        MapIs::Partial => format!(
            "Drift is not counted: not all the code is in the map {name}, as while it is \
             indexed."
        ),
        MapIs::NoState => {
            format!("Drift is not told: the map {name} has none of the states named.")
        }
    };
    if !map.no_state.is_empty() {
        let _ = write!(text, " Not states of the map: {}.", map.no_state.join(", "));
    }
    text
}

/// What the page marks, for the agent to talk of: each kind headed, and
/// left out when there is none of it.
fn marked(contract: &Contract) -> String {
    let untold = contract.freshness.unknown.as_deref();
    let mut parts = Vec::new();
    let undecided = undecided(contract);
    if !undecided.is_empty() {
        parts.push(format!(
            "Undecided cells of the situations the rules reach:{undecided}"
        ));
    }
    let records: Vec<(&str, &Record<Judged>)> = contract
        .targets()
        .into_iter()
        .flat_map(|(id, proof)| {
            proof
                .records
                .iter()
                .filter(|record| record.current)
                .map(move |record| (id, record))
        })
        .collect();
    let said = |verdict: Judged| {
        records
            .iter()
            .filter(|(_, record)| record.said == Finding::Verdict(verdict))
            .map(|(id, record)| format!("{id}: {}", record_said(record, verdict_word, untold)))
            .collect::<Vec<_>>()
    };
    // With no evidence file, the counts say that every target is.
    if contract.evidence.is != EvidenceIs::Absent {
        let unverified: Vec<String> = contract
            .targets()
            .into_iter()
            .filter(|(_, proof)| proof.owed == Owed::Unverified)
            .map(|(id, _)| id.to_owned())
            .collect();
        parts.extend(listed("Unverified", &unverified));
    }
    parts.extend(listed("Non-conformant", &said(Judged::NonConformant)));
    parts.extend(listed("Inconclusive", &said(Judged::Inconclusive)));
    let aged = |stale: bool, untold: Option<&str>| {
        let targets = records
            .iter()
            .filter(|(_, record)| is_aged(&record.fresh, stale))
            .map(|(id, record)| format!("{id}: {}", record_said(record, verdict_word, untold)));
        let mutations = contract.mutations.iter().flat_map(|mutation| {
            mutation
                .records
                .iter()
                .filter(|record| record.current && is_aged(&record.fresh, stale))
                .map(|record| {
                    format!(
                        "{}: {}",
                        mutation.id,
                        record_said(record, outcome_word, untold)
                    )
                })
        });
        targets.chain(mutations).collect::<Vec<_>>()
    };
    parts.extend(listed("Stale", &aged(true, untold)));
    // Said once, at the top, when it is of every record.
    if untold.is_none() {
        let shared = shared_unknown(contract);
        let head = shared.map_or_else(
            || "Freshness unknown".to_owned(),
            |why| format!("Freshness unknown, {why}"),
        );
        parts.extend(listed(&head, &aged(false, shared)));
    }
    parts.extend(listed("Survived", &ended(contract, Outcome::Survived)));
    let mut not_run = ended(contract, Outcome::NotRun);
    // With evidence that does not read, whether one ran is not known.
    if contract.summary.mutations.is_some() {
        not_run.extend(
            contract
                .mutations
                .iter()
                .filter(|mutation| !mutation.run)
                .map(|mutation| format!("{}, with no record", mutation.id)),
        );
    }
    parts.extend(listed("Mutations not run", &not_run));
    parts.extend(listed("Drift", &drift_said(contract)));
    parts.join("\n")
}

/// The mutations that ended as `outcome`, each with what it protects and
/// what its record says.
fn ended(contract: &Contract, outcome: Outcome) -> Vec<String> {
    let untold = contract.freshness.unknown.as_deref();
    let mutations = contract.mutations.iter().flat_map(|mutation| {
        let records = mutation.records.iter();
        let records =
            records.filter(move |record| record.current && record.said == Finding::Result(outcome));
        records.map(move |record| {
            format!(
                "{}, which protects {}: {}",
                mutation.id,
                protects(mutation),
                record_said(record, outcome_word, untold)
            )
        })
    });
    mutations.collect()
}

/// Why the freshness of the current records is unknown, where several
/// are and all give one reason: said once at their head, not on each.
fn shared_unknown(contract: &Contract) -> Option<&str> {
    let of_targets = contract
        .targets()
        .into_iter()
        .flat_map(|(_, proof)| &proof.records)
        .filter(|record| record.current)
        .map(|record| &record.fresh);
    let of_mutations = contract
        .mutations
        .iter()
        .flat_map(|mutation| &mutation.records)
        .filter(|record| record.current)
        .map(|record| &record.fresh);
    let mut whys = of_targets
        .chain(of_mutations)
        .filter_map(|fresh| match fresh {
            Fresh::Unknown { why } => Some(why.en.as_str()),
            Fresh::Fresh | Fresh::Stale { .. } => None,
        });
    let first = whys.next()?;
    let mut rest = whys.peekable();
    rest.peek()?;
    rest.all(|why| why == first).then_some(first)
}

/// The drift of the states the contract names, a line each: what
/// writes what, where, who names the state, and why it was agreed to,
/// if it was.
fn drift_said(contract: &Contract) -> Vec<String> {
    let Some(drift) = contract.map.as_ref().and_then(|map| map.drift.as_ref()) else {
        return Vec::new();
    };
    drift
        .iter()
        .map(|drift| {
            let mut named = Vec::new();
            if drift.contract {
                named.push("the contract".to_owned());
            }
            named.extend(drift.items.iter().cloned());
            let sites: Vec<&str> = drift.sites.iter().map(|site| site.text.as_str()).collect();
            let more = match drift.more {
                0 => String::new(),
                more => format!(" and {more} more"),
            };
            let agreed = drift
                .agreed
                .as_ref()
                .map_or_else(String::new, |why| format!(" Agreed, so not counted: {why}"));
            format!(
                "{} ({}), at {}{more}. Named by {}.{agreed}",
                drift.text,
                drift.id,
                sites.join(", "),
                named.join(", ")
            )
        })
        .collect()
}

/// `lines` under `head`, at most [`TOLD`] of them; nothing for none.
fn listed(head: &str, lines: &[String]) -> Option<String> {
    if lines.is_empty() {
        return None;
    }
    let mut text = format!("{head}:");
    for line in lines.iter().take(TOLD) {
        let _ = write!(text, "\n- {line}");
    }
    if lines.len() > TOLD {
        let _ = write!(
            text,
            "\n- and {} more, which the page shows",
            lines.len() - TOLD
        );
    }
    Some(text)
}

fn is_aged(fresh: &Fresh, stale: bool) -> bool {
    match fresh {
        Fresh::Fresh => false,
        Fresh::Stale { .. } => stale,
        Fresh::Unknown { .. } => !stale,
    }
}

/// The undecided cells of the situations the rules reach, a line a
/// situation, at most [`TOLD`].
fn undecided(contract: &Contract) -> String {
    let matrix = &contract.matrix;
    let rows: Vec<String> = matrix
        .rows
        .iter()
        .filter(|row| row.reached)
        .filter_map(|row| {
            let events: Vec<&str> = row
                .cells
                .iter()
                .zip(&matrix.events)
                .filter(|(cell, _)| matches!(cell, Cell::Undecided { .. }))
                .map(|(_, event)| event.id.as_str())
                .collect();
            (!events.is_empty())
                .then(|| format!("\n- {}/{} on {}", row.state, row.view, events.join(", ")))
        })
        .collect();
    let mut text: String = rows.iter().take(TOLD).map(String::as_str).collect();
    if rows.len() > TOLD {
        let _ = write!(
            text,
            "\n- and {} more situations, which the page shows",
            rows.len() - TOLD
        );
    }
    text
}

fn verdict_word(verdict: Judged) -> &'static str {
    match verdict {
        Judged::Conformant => "conformant",
        Judged::NonConformant => "non-conformant",
        Judged::Inconclusive => "inconclusive",
    }
}

fn outcome_word(outcome: Outcome) -> &'static str {
    match outcome {
        Outcome::Killed => "killed",
        Outcome::Survived => "survived",
        Outcome::NotRun => "not run",
    }
}

/// A record in a line: what it says, where it is from, and how it
/// stands against the code, but for a freshness that is unknown for
/// `untold`, why no record's is told, which the agent was told once.
/// The tests of a mutation's follow, a line for those that caught it,
/// those that did not, and those that failed without it too.
fn record_said<F: Copy>(
    record: &Record<F>,
    word: fn(F) -> &'static str,
    untold: Option<&str>,
) -> String {
    let (Finding::Verdict(said) | Finding::Result(said)) = record.said;
    let mut text = word(said).to_owned();
    if let Some(by) = &record.by {
        let _ = write!(text, ", by {by}");
    }
    if let Some(test) = &record.test {
        let _ = write!(text, ", test {test}");
    }
    if let Some(trace) = &record.trace {
        let missing = if trace.missing {
            " (the project has no such trace)"
        } else {
            ""
        };
        let _ = write!(text, ", trace {}{missing}", trace.text);
    }
    match (&record.commit, &record.at) {
        (Some(commit), Some(at)) => {
            let _ = write!(text, ", at {commit} ({at})");
        }
        (Some(commit), None) => {
            let _ = write!(text, ", at {commit}");
        }
        (None, Some(at)) => {
            let _ = write!(text, ", at no commit ({at})");
        }
        (None, None) => {}
    }
    if record.dirty {
        text.push_str(", run on uncommitted changes");
    }
    let already: &[String] = match &record.baseline {
        Some(Baseline::Told(already)) => already,
        Some(Baseline::NotTold) => {
            text.push_str(", the baseline not told");
            &[]
        }
        None => &[],
    };
    let told_once =
        matches!(&record.fresh, Fresh::Unknown { why } if Some(why.en.as_str()) == untold);
    match (told_once, &record.reason) {
        (true, None) => text.push('.'),
        (true, Some(reason)) => {
            let _ = write!(text, ": {reason}");
        }
        (false, None) => {
            let _ = write!(text, ": {}", fresh_said(&record.fresh));
        }
        (false, Some(reason)) => {
            let _ = write!(text, ": {} {reason}", fresh_said(&record.fresh));
        }
    }
    // A line each, and each test quoted: a test's name may have commas.
    for (head, tests) in [
        ("caught by", record.caught.as_slice()),
        ("was to fail and passed", &record.missed),
        (
            "failed without the mutation too, so no evidence of it",
            already,
        ),
    ] {
        if !tests.is_empty() {
            let _ = write!(text, "\n  - {head}: `{}`", tests.join("`, `"));
        }
    }
    text
}

/// How a record stands against the code, with why.
fn fresh_said(fresh: &Fresh) -> String {
    match fresh {
        Fresh::Fresh => "fresh.".to_owned(),
        Fresh::Unknown { why } => format!("freshness unknown, {}.", why.en),
        Fresh::Stale { why } => {
            let why: Vec<String> = why.iter().map(ToString::to_string).collect();
            format!("stale: {}.", why.join("; "))
        }
    }
}

fn protects(mutation: &Mutation) -> String {
    mutation
        .protects
        .iter()
        .map(|protected| protected.id.as_str())
        .collect::<Vec<_>>()
        .join(", ")
}

fn situation(at: &At) -> String {
    format!("{}/{}", at.state, at.view)
}

/// `n` of `what`, in the plural but for one.
fn counted(n: usize, what: &str) -> String {
    if n == 1 {
        format!("1 {what}")
    } else {
        format!("{n} {what}s")
    }
}

/// The situations a rule or a way out is about, as `state/view`, with
/// `any` for what it leaves out.
fn when_said(when: &When) -> String {
    let part = |ids: &Option<Vec<String>>| {
        ids.as_ref()
            .map_or_else(|| "any".to_owned(), |ids| ids.join("|"))
    };
    format!("{}/{}", part(&when.state), part(&when.view))
}

/// What is at the place shown.
fn at_shown(contract: &Contract, shown: &Shown<'_>) -> String {
    match shown {
        Shown::Rule(rule) => format!(
            "At the rule {}{}",
            rule_said(rule),
            proof_said(contract, &rule.proof)
        ),
        Shown::Invariant(invariant) => invariant_said(contract, invariant),
        Shown::Path(path) => path_said(contract, path),
        Shown::Mutation(mutation) => mutation_said(contract, mutation),
        Shown::Situation(row) => situation_said(contract, row),
        Shown::Cell {
            row,
            column,
            cell,
            rule,
        } => {
            let event = match column.kind {
                Kind::Operation => "an operation",
                Kind::Retry => "a retry",
                Kind::Cancel => "a cancel",
                Kind::Fault => "a fault",
            };
            let mut text = format!(
                "At the cell {}/{} on {} ({event}), in {}: ",
                row.state,
                row.view,
                column.id,
                row_is(row)
            );
            match (cell, rule) {
                (Cell::Undecided { met }, _) => {
                    text.push_str("undecided: no rule decides it.");
                    text.push_str(&met_said(met));
                }
                (_, Some(rule)) => {
                    let _ = write!(
                        text,
                        "decided by the rule {}{}",
                        rule_said(rule),
                        proof_said(contract, &rule.proof)
                    );
                }
                (Cell::Decided { rule, .. } | Cell::Impossible { rule }, None) => {
                    let _ = write!(text, "decided by the rule {rule}.");
                }
            }
            text
        }
    }
}

/// `a situation the rules reach`, and what else a row is.
fn row_is(row: &Row) -> String {
    let mut is = vec![if row.reached {
        "a situation the rules reach"
    } else {
        "a situation the rules do not reach"
    }];
    if row.start {
        is.push("where it starts");
    }
    if row.unknown {
        is.push("unknown");
    }
    is.join(", ")
}

/// A rule after its id: what it is about, and what it says.
fn rule_said(rule: &Rule) -> String {
    let on = rule
        .on
        .as_ref()
        .map_or_else(|| "any event".to_owned(), |on| on.join(", "));
    let says = match &rule.decided {
        Decided::Expect { answer, next } => {
            let then = match (&next.state, &next.view) {
                (None, None) => "the situation stays".to_owned(),
                (state, view) => format!(
                    "then {}/{}",
                    state.as_deref().unwrap_or("the same state"),
                    view.as_deref().unwrap_or("the same view")
                ),
            };
            format!("expect \"{answer}\", {then}")
        }
        Decided::Impossible { reason } => format!("impossible: {reason}"),
    };
    let note = rule
        .note
        .as_ref()
        .map_or_else(String::new, |note| format!(" Note: {note}"));
    format!(
        "{}: when {}, on {on}: {says}. It decides {}, {} in situations the rules reach.{note}",
        rule.id,
        when_said(&rule.when),
        counted(rule.cells, "cell"),
        rule.reached
    )
}

/// What the evidence says of a target, after what it is: its records,
/// the current ones and the earlier runs, the mutations that guard it,
/// its drift, and what its freshness watches.
fn proof_said(contract: &Contract, proof: &Proof) -> String {
    let untold = contract.freshness.unknown.as_deref();
    let mut text = String::new();
    match proof.owed {
        Owed::NotKnown => text.push_str("\nNot known: the evidence file does not read."),
        Owed::Unverified => text.push_str("\nUnverified: no record is of it."),
        Owed::Nothing if proof.records.is_empty() => text.push_str(
            "\nNothing to verify: a rule that says impossible is no target, and no checked \
             trace met a cell of it.",
        ),
        Owed::Nothing | Owed::Recorded => {}
    }
    for record in &proof.records {
        let earlier = if record.current {
            ""
        } else {
            "an earlier run, not counted: "
        };
        let _ = write!(
            text,
            "\n- {earlier}{}",
            record_said(record, verdict_word, untold)
        );
    }
    for id in &proof.guarded_by {
        let Some(mutation) = contract.mutations.iter().find(|one| &one.id == id) else {
            continue;
        };
        let ended: Vec<String> = mutation
            .records
            .iter()
            .filter(|record| record.current)
            .map(|record| record_said(record, outcome_word, untold))
            .collect();
        let ended = if ended.is_empty() {
            "not run, with no record.".to_owned()
        } else {
            ended.join("\nand ")
        };
        let _ = write!(text, "\nGuarded by the mutation {id}: {ended}");
    }
    if !proof.drift.is_empty() {
        let _ = write!(
            text,
            "\nDrift of a state it names: {}.",
            proof.drift.join(", ")
        );
    }
    if !proof.watches.is_empty() {
        let _ = write!(
            text,
            "\nIts freshness watches {}.",
            proof.watches.join(", ")
        );
    }
    text
}

fn invariant_said(contract: &Contract, invariant: &Invariant) -> String {
    format!(
        "At the invariant {}: {}{}",
        invariant.id,
        invariant.says,
        proof_said(contract, &invariant.proof)
    )
}

fn path_said(contract: &Contract, path: &PathDrawn) -> String {
    let by = match path.by {
        By::Query => "query",
        By::Retry => "retry",
        By::Takeover => "takeover",
        By::Wait => "wait",
        By::Person => "person",
    };
    let on = path.on.as_ref().map_or_else(
        || ", handed to a person".to_owned(),
        |on| format!(", taking {on}"),
    );
    let within = path.within.as_ref().map_or_else(
        || ", with no deadline".to_owned(),
        |within| format!(", within {within}"),
    );
    let says = path
        .says
        .as_ref()
        .map_or_else(String::new, |says| format!(" {says}"));
    let mut text = format!(
        "At the way out {}: from {}, by {by}{on}{within}.{says}",
        path.id,
        when_said(&path.from)
    );
    for unknown in &contract.recovery.unknowns {
        for way in unknown.ways.iter().filter(|way| way.path == path.id) {
            let reached = if unknown.reached {
                ""
            } else {
                " (not reached)"
            };
            let _ = write!(
                text,
                "\n- from {}/{}{reached}: {}",
                unknown.state,
                unknown.view,
                way_said(&way.path, &way.does)
            );
        }
    }
    text.push_str(&proof_said(contract, &path.proof));
    text
}

fn mutation_said(contract: &Contract, mutation: &Mutation) -> String {
    let untold = contract.freshness.unknown.as_deref();
    let at = mutation
        .at
        .as_ref()
        .map_or_else(String::new, |at| format!(" ({})", at.text));
    let protects: Vec<String> = mutation
        .protects
        .iter()
        .map(|protected| {
            let kind = match protected.kind {
                ItemKind::Rule => "the rule",
                ItemKind::Invariant => "the invariant",
                ItemKind::Path => "the way out",
                ItemKind::Mutation => "the mutation",
            };
            format!("{kind} {}", protected.id)
        })
        .collect();
    let mut text = format!(
        "At the mutation {}: {}{at} It protects {}; with it broken, these should fail: `{}`.",
        mutation.id,
        mutation.breaks,
        protects.join(", "),
        mutation.fail.join("`, `")
    );
    if contract.summary.mutations.is_none() {
        text.push_str("\nNot known: the evidence file does not read.");
    } else if !mutation.run {
        text.push_str("\nNot run: no record says how it ended.");
    }
    for record in &mutation.records {
        let earlier = if record.current {
            ""
        } else {
            "an earlier run, not counted: "
        };
        let _ = write!(
            text,
            "\n- {earlier}{}",
            record_said(record, outcome_word, untold)
        );
        if let Some(diff) = &record.diff {
            let _ = write!(text, "\n  - the change:\n```diff\n{}\n```", diff.trim_end());
        }
    }
    if !mutation.watches.is_empty() {
        let _ = write!(
            text,
            "\nIts freshness watches {}.",
            mutation.watches.join(", ")
        );
    }
    text
}

/// A row of the matrix: what each event comes to there, and the way out
/// of it when it is unknown.
fn situation_said(contract: &Contract, row: &Row) -> String {
    let mut text = format!(
        "At the situation {}/{}, {}:",
        row.state,
        row.view,
        row_is(row)
    );
    for (cell, event) in row.cells.iter().zip(&contract.matrix.events) {
        let _ = match cell {
            Cell::Decided { rule, next } => write!(
                text,
                "\n- on {}: {rule}, then {}{}",
                event.id,
                situation(next),
                if next.unknown {
                    ", which is unknown"
                } else {
                    ""
                }
            ),
            Cell::Impossible { rule } => {
                write!(text, "\n- on {}: impossible, by {rule}", event.id)
            }
            Cell::Undecided { met } => write!(
                text,
                "\n- on {}: undecided{}",
                event.id,
                match met.len() {
                    0 => String::new(),
                    runs => format!(", and met by {}", counted(runs, "request")),
                }
            ),
        };
    }
    let unknown = contract
        .recovery
        .unknowns
        .iter()
        .find(|unknown| unknown.state == row.state && unknown.view == row.view);
    if let Some(unknown) = unknown {
        let exit = match &unknown.exit {
            Exit::Out { by, soonest } => format!("a way out within a deadline: {by}, {soonest}"),
            Exit::NoDeadline { by } => {
                format!("a way out with no deadline: {}", by.join(", "))
            }
            Exit::None => "no way out".to_owned(),
        };
        let _ = write!(text, "\nIt is unknown, with {exit}.");
        for way in &unknown.ways {
            let _ = write!(text, "\n- {}", way_said(&way.path, &way.does));
        }
    }
    text
}

#[cfg(test)]
mod tests;
