//! `show_trace`: shows the human a trace of the project on the stage, at
//! a step, and tells the agent what the page marks and what is at that
//! step, as [`crate::contracts::trace`] worked it out, so that the two talk of the
//! same picture. A trace that does not read is shown with its problems,
//! which the agent is told with how a trace is written.

use std::collections::BTreeSet;
use std::fmt::Write as _;
use std::path::Path;

use serde_json::{Value, json};
use tokio::sync::mpsc::UnboundedSender;

use super::ask;
use crate::agent::mcp::ToolRequest;
use crate::contracts::pattern::Drawn;
use crate::contracts::trace::{
    Band, BandKind, Beside, Cell, Check, Doubt, Effect, FORMAT, Form, Is, Judged, Mark, Row, Side,
    Source, Stands, Step, Told, Trace, Which,
};

pub(super) const SHOW_TRACE: &str = "show_trace";

/// How many of a trace's marked steps the agent is told.
const MARKS_TOLD: usize = 12;

pub(super) fn tool() -> Value {
    json!({
        "name": SHOW_TRACE,
        "description": "Shows the human a trace of the project on a tab of the stage, as a \
            timeline: each step as a column, the true state of the facts it is about, what \
            each actor believes of them meanwhile (agreeing, differing, pending or unknown, \
            with deadlines), the messages between them, those lost marked ✕, and the verdict \
            if the trace says one. A trace is a run of one contract, a file of \
            `contracts/<contract>/runs/` (`model/` for a run of its model), or any other, a \
            file of `traces` in the project's folder or a repository's. It is Cox's own \
            form, `<name>.json`, which you write from a test's log or a history, or ITF as \
            Quint or Apalache write it, `<name>.itf.json`, drawn as lanes through a lens, \
            `<name>.lens.json`. Answers what is at the step shown, the \
            marked steps, and what a check of the trace against its contract found \
            (`check_contract` makes one); for a trace that does not read, its problems and how one is \
            written, which a name the project has no trace of answers too.",
        "inputSchema": {
            "type": "object",
            "properties": {
                "trace": {
                    "type": "string",
                    "description": "The trace's name: its file's without `.json` or `.itf.json`, \
                        after its contract's and `/` for a run of one, as `order/normal` or \
                        `order/model/no-duplicate-order.normal`, and all of it after its \
                        repository's and `/` for a repository's, as `app/order/normal`.",
                },
                "step": {
                    "type": ["integer", "string"],
                    "description": "Where to open it: a step's number, 0 for the start, or \
                        its `id`. The verdict's step when not given, else its check's, \
                        else the start.",
                },
            },
            "required": ["trace"],
        },
    })
}

/// Reads the trace `arguments` name, asks the stage to show it at the step
/// they name, and answers what is there; an error, with nothing shown, for
/// a name there is no trace of or a step it does not have.
pub(super) async fn show_trace(
    arguments: &Value,
    cwd: &Path,
    requests: &UnboundedSender<ToolRequest>,
) -> Result<String, String> {
    let asked = arguments
        .get("trace")
        .and_then(Value::as_str)
        .ok_or("trace is required: a trace's name, as a string")?
        .to_owned();
    let folder = cwd.to_owned();
    let told =
        tokio::task::spawn_blocking(move || crate::contracts::trace::told(&folder, &asked, None))
            .await
            .map_err(|error| format!("the trace could not be read: {error}"))?;
    match told {
        Told::Missing { name, names } if names.is_empty() => Err(format!(
            "the project has no traces yet, so none named {name}. {FORMAT}"
        )),
        Told::Missing { name, names } => Err(format!(
            "the project has no trace {name}; its traces are: {}",
            names.join(", ")
        )),
        // Only a page that gives the tag it has is told so.
        Told::Same { .. } => Err("the trace could not be read".to_owned()),
        Told::Invalid {
            name,
            file,
            lens,
            problems,
            ..
        } => {
            ask(
                requests,
                ToolRequest::ShowTrace {
                    trace: name.clone(),
                    step: None,
                },
            )?;
            let files = match lens {
                Some(lens) => format!("{file}, through the lens {lens}"),
                None => file,
            };
            let mut text = format!(
                "The trace `{name}` ({files}) does not read. The stage shows the human these \
                 problems in its place:"
            );
            for problem in problems {
                let _ = write!(text, "\n- {problem}");
            }
            let _ = write!(text, "\n\n{FORMAT}");
            Ok(text)
        }
        Told::Drawn {
            name,
            file,
            lens,
            trace,
            beside,
            ..
        } => {
            let step = step_of(&name, &trace, arguments.get("step"))?;
            ask(
                requests,
                ToolRequest::ShowTrace {
                    trace: name.clone(),
                    step: Some(step),
                },
            )?;
            let mut text = told_at(&name, &file, lens.as_deref(), &trace, step);
            if let Some(beside) = &beside {
                let _ = write!(text, "\n{}", others(beside, &name));
            }
            Ok(text)
        }
    }
}

/// The step `asked` names of the trace `name`, by its number or its id:
/// with none asked for, the verdict's, else its check's, else the start.
///
/// # Errors
///
/// When the trace has no such step, with those it has.
fn step_of(name: &str, trace: &Trace, asked: Option<&Value>) -> Result<usize, String> {
    let last = trace.steps.len().saturating_sub(1);
    let found = match asked {
        None | Some(Value::Null) => {
            let checked = trace.check.as_ref().and_then(|check| check.at);
            return Ok(trace
                .verdict
                .as_ref()
                .and_then(|verdict| verdict.at)
                .or(checked)
                .unwrap_or(0));
        }
        Some(Value::Number(number)) => number
            .as_u64()
            .and_then(|number| usize::try_from(number).ok())
            .filter(|number| *number <= last)
            .ok_or_else(|| format!("no step {number}")),
        Some(Value::String(id)) => trace
            .steps
            .iter()
            .position(|step| step.id.as_deref() == Some(id))
            .or_else(|| id.parse().ok().filter(|number| *number <= last))
            .ok_or_else(|| format!("no step named {id}")),
        Some(_) => return Err("step is to be a step's number, or its id as a string".to_owned()),
    };
    found.map_err(|what| {
        let ids: Vec<&str> = trace
            .steps
            .iter()
            .filter_map(|step| step.id.as_deref())
            .collect();
        let named = if ids.is_empty() {
            String::new()
        } else {
            format!(", named {}", ids.join(", "))
        };
        format!("the trace {name} has {what}; its steps are 0 to {last}{named}")
    })
}

/// What the agent is told of `trace`, named `name` and read from `file`,
/// shown at `step`: what it is and where it is from, its verdict, its
/// lanes and facts, the marked steps, at most [`MARKS_TOLD`], the steps
/// whose order is not known, the references the Map lacks, and what is
/// at the step, fact by fact: the truth, then what each actor believes
/// of it.
fn told_at(name: &str, file: &str, lens: Option<&str>, trace: &Trace, step: usize) -> String {
    let last = trace.steps.len().saturating_sub(1);
    let form = match (trace.form, lens) {
        (Form::Cox, _) => "a Cox trace".to_owned(),
        (Form::ItfWithLens, Some(lens)) => format!("ITF through the lens {lens}"),
        (Form::ItfWithLens, None) => "ITF through a lens".to_owned(),
        (Form::Itf, _) => "ITF with no lens, drawn as its variables".to_owned(),
    };
    let mut text = format!(
        "Shown the trace `{name}` ({file}, {form}) at step {step}, of steps 0 to {last}.\n{}",
        trace.title
    );
    if let Some(from) = from(trace) {
        let _ = write!(text, "\n{from}");
    }
    let _ = match &trace.verdict {
        Some(verdict) => {
            let is = judged(verdict.is);
            let at = verdict
                .at
                .map_or_else(String::new, |at| format!(", at step {at}"));
            let by = verdict
                .by
                .as_ref()
                .map_or_else(String::new, |by| format!(", by {by}"));
            write!(text, "\nVerdict: {is}{at}{by}: {}", verdict.reason)
        }
        None => write!(
            text,
            "\nNo verdict is said: nothing judged the trace, and the page draws it as neither \
             conformant nor not."
        ),
    };
    if let Some(check) = &trace.check {
        let _ = write!(text, "\n{}", checked(check));
    }
    if let Some(drawn) = &trace.pattern {
        let _ = write!(text, "\n{}", of_pattern(drawn));
    }
    let _ = write!(text, "\n{}", drawn_as(trace));
    let marked: Vec<(usize, &Step)> = trace
        .steps
        .iter()
        .enumerate()
        .filter(|(_, step)| !step.marks.is_empty())
        .collect();
    if !marked.is_empty() {
        text.push_str("\nMarked steps:");
        for (at, marked) in marked.iter().take(MARKS_TOLD) {
            let _ = write!(
                text,
                "\n- {at} {}{}: {}",
                marked.label,
                marked
                    .by
                    .as_ref()
                    .map_or_else(String::new, |by| format!(" ({by})")),
                marks(trace, *at).join("; ")
            );
        }
        if marked.len() > MARKS_TOLD {
            let _ = write!(
                text,
                "\n- and {} more, which the page marks",
                marked.len() - MARKS_TOLD
            );
        }
    }
    let uncertain: Vec<String> = trace
        .steps
        .iter()
        .enumerate()
        .flat_map(|(at, step)| {
            step.uncertain_with
                .iter()
                .filter(move |with| **with > at)
                .map(move |with| format!("{at} and {with}"))
        })
        .collect();
    if !uncertain.is_empty() {
        let _ = write!(
            text,
            "\nOrder uncertain: steps {} (their times overlap).",
            uncertain.join(", ")
        );
    }
    let lacking = lacking(trace);
    if !lacking.is_empty() {
        let _ = write!(
            text,
            "\nNot on the map, so drawn as text: {}.",
            lacking.join(", ")
        );
    }
    let _ = write!(text, "\n{}", at_step(trace, step));
    text
}

/// The word for what was judged, as the page has it.
fn judged(is: Judged) -> &'static str {
    match is {
        Judged::Conformant => "conformant",
        Judged::NonConformant => "non-conformant",
        Judged::Inconclusive => "inconclusive",
    }
}

/// What the other runs in which the same went wrong came to, the model's
/// and the code's.
fn others(beside: &Beside, name: &str) -> String {
    let paired = &beside.paired;
    let mut text = format!(
        "This is a run of the {}. The runs in which the same went wrong ({}):",
        match beside.on {
            Which::Model => "model",
            Which::Code => "code",
        },
        paired.says
    );
    for (side, of) in [("Model", &paired.model), ("Code", &paired.code)] {
        let said = match of {
            Side::NotRun => "not run".to_owned(),
            Side::NotAsked => {
                "not asked: it is asked of each scenario the contract has, alone".to_owned()
            }
            Side::Ran { runs, .. } => {
                let runs = runs.iter().map(|run| {
                    let shown = if run.trace == name { ", shown" } else { "" };
                    let doubt = match run.doubt {
                        Some(Doubt::Old) => ", out of date",
                        Some(Doubt::Hand) => ", written by hand, so it shows nothing of the code",
                        Some(Doubt::Check) => ", its check out of date",
                        None => "",
                    };
                    format!("{} (`{}`{shown}{doubt})", judged(run.is), run.trace)
                });
                runs.collect::<Vec<_>>().join(", ")
            }
        };
        let _ = write!(text, "\n- {side}: {said}");
    }
    text
}

/// What a run of a pattern came to, as its page says it: the run in one
/// sentence, the effects there are too many of, what it says of each
/// property, and where the server did something else than the contract
/// says.
fn of_pattern(drawn: &Drawn) -> String {
    let mut text = format!(
        "A run of the pattern {}, of the contract {}: {}",
        drawn.name, drawn.contract, drawn.headline.en
    );
    for effect in drawn.effects.iter().filter(|effect| effect.over) {
        let _ = write!(
            text,
            "\n- {}: {} made, {} wanted{}",
            effect.name,
            effect.actual,
            effect.expected,
            if effect.irreversible {
                ", and it cannot be taken back"
            } else {
                ""
            }
        );
    }
    text.push_str("\nThe properties of the contract in it:");
    for property in &drawn.properties {
        let _ = write!(
            text,
            "\n- {}{}: {}: {}",
            property.id,
            (property.scenario).map_or_else(String::new, |scenario| format!(".{scenario}")),
            judged(property.is),
            property.reason
        );
        if let Some(step) = property.step {
            let _ = write!(text, " (step {step})");
        }
    }
    for parted in &drawn.parted {
        let _ = write!(
            text,
            "\nAt step {} the server parts from the contract. {}",
            parted.step, parted.says
        );
    }
    text
}

/// What a trace's check found, as its file says, and whether the file
/// still stands: the page shows the same under the trace's own verdict.
fn checked(check: &Check) -> String {
    let file = &check.file;
    let at = |at: Option<usize>| at.map_or_else(String::new, |at| format!(", at step {at}"));
    let reason = check.reason.as_deref().unwrap_or_default();
    let mut text = match (&check.contract, check.is, check.bindings.len()) {
        (Some(contract), Some(is), _) => format!(
            "Checked against the contract {contract} ({file}): {}{}: {reason}",
            judged(is),
            at(check.at)
        ),
        (None, Some(is), bindings @ 1..) => format!(
            "Checked through {bindings} bindings ({file}): {}{}: {reason}",
            judged(is),
            at(check.at)
        ),
        _ => format!("Checked ({file}), but what was found cannot be told."),
    };
    let _ = match &check.stands {
        Stands::Current => Ok(()),
        Stands::Stale {
            trace,
            contract,
            contracts,
        } => {
            let named = match contracts.as_slice() {
                [] => "the contract".to_owned(),
                [one] => format!("the contract {one}"),
                [all @ .., last] => format!("the contracts {} and {last}", all.join(", ")),
            };
            let changed = match (trace, contract) {
                (true, true) => format!("the trace and {named}"),
                (true, false) => "the trace".to_owned(),
                _ => named,
            };
            write!(
                text,
                " Out of date: {changed} changed since. Check it again with `check_contract`."
            )
        }
        Stands::Unknown { why } => write!(
            text,
            " Whether it still stands cannot be told: {why}. Check it again with `check_contract`."
        ),
    };
    for of in &check.bindings {
        let _ = write!(
            text,
            "\n- {} against the contract {}: {}{}: {}",
            of.who,
            of.contract,
            judged(of.is),
            at(of.at),
            of.reason
        );
    }
    text
}

/// Where `trace` is from, if it says.
fn from(trace: &Trace) -> Option<String> {
    let about = &trace.about;
    let mut said = Vec::new();
    let source = about.source.map(|source| match source {
        Source::ModelCheck => "a model check",
        Source::FaultInjection => "a fault-injection test",
        Source::Test => "a test",
        Source::History => "a real history",
        Source::Hand => "written by hand",
    });
    let commit = about
        .commit
        .as_ref()
        .map(|commit| format!("at commit {commit}"));
    match (source, commit) {
        (Some(source), Some(commit)) => said.push(format!("Source: {source}, {commit}.")),
        (Some(source), None) => said.push(format!("Source: {source}.")),
        (None, Some(commit)) => said.push(format!("Source: {commit}.")),
        (None, None) => {}
    }
    if let Some(tool) = &about.tool {
        said.push(format!("Tool: {tool}."));
    }
    if let Some(cause) = &about.cause {
        said.push(format!("Cause: {cause}"));
    }
    (!said.is_empty()).then(|| said.join(" "))
}

/// The lanes and the facts `trace` is drawn as, or the variables of one
/// with no lanes.
fn drawn_as(trace: &Trace) -> String {
    let lanes: Vec<String> = trace
        .bands
        .iter()
        .filter(|band| band.kind == BandKind::Lane)
        .map(|band| {
            let mut of = Vec::new();
            if band.name != band.id {
                of.push(band.name.clone());
            }
            if let Some(place) = &band.place {
                of.push(format!("place {}", place.id));
            }
            if of.is_empty() {
                band.id.clone()
            } else {
                format!("{} ({})", band.id, of.join(", "))
            }
        })
        .collect();
    let rows = |kind: BandKind| -> Vec<String> {
        trace
            .bands
            .iter()
            .filter(|band| band.kind == kind)
            .flat_map(|band| &band.rows)
            .map(|row| match row.effect {
                Some(Effect::Commit) => format!("{} (commit)", row.id),
                Some(Effect::Irreversible) => format!("{} (irreversible)", row.id),
                None => row.id.clone(),
            })
            .collect()
    };
    let facts = rows(BandKind::Truth);
    let variables = rows(BandKind::State);
    let mut said = Vec::new();
    if !lanes.is_empty() {
        said.push(format!("Lanes: {}.", lanes.join(", ")));
    }
    if !facts.is_empty() {
        said.push(format!("Facts: {}.", facts.join(", ")));
    }
    if !variables.is_empty() {
        said.push(format!("Variables: {}.", variables.join(", ")));
    }
    said.join(" ")
}

/// What the step `at` of `trace` is marked for, each mark in words.
fn marks(trace: &Trace, at: usize) -> Vec<String> {
    let mut said = Vec::new();
    for mark in &trace.steps[at].marks {
        match mark {
            Mark::Commit => said.extend(moved(trace, at, Effect::Commit)),
            Mark::Irreversible => said.extend(moved(trace, at, Effect::Irreversible)),
            Mark::Lost => said.extend(lost(trace, at)),
            Mark::Retry => said.extend(
                trace
                    .messages
                    .iter()
                    .filter(|message| message.sent == at)
                    .filter_map(|message| {
                        Some(format!(
                            "{} retries {}",
                            message.id,
                            message.retries.as_ref()?
                        ))
                    }),
            ),
            Mark::Unknown => said.extend(turned(trace, at, |lane, fact, is| match is {
                Is::Unknown { until, .. } => Some(match until {
                    Some(until) => format!("{lane} unknown about {fact}, until {until}"),
                    None => format!("{lane} unknown about {fact}"),
                }),
                _ => None,
            })),
            Mark::Differs => said.extend(turned(trace, at, |lane, fact, is| match is {
                Is::Differs { text, truth } => Some(format!(
                    "{lane} believes {text} of {fact}; the truth is {}",
                    truth.as_deref().unwrap_or("none")
                )),
                _ => None,
            })),
            Mark::Overdue => said.extend(turned(trace, at, |lane, fact, is| match is {
                Is::Pending {
                    overdue: true,
                    until,
                    ..
                }
                | Is::Unknown {
                    overdue: true,
                    until,
                    ..
                } => Some(format!(
                    "{lane} about {fact} is overdue, past {}",
                    until.as_deref().unwrap_or("its deadline")
                )),
                _ => None,
            })),
            Mark::Verdict => said.push("the verdict's step".to_owned()),
            Mark::Kept | Mark::Breach | Mark::Doubt => {
                let (is, what) = match mark {
                    Mark::Kept => (Judged::Conformant, "keeps the contract"),
                    Mark::Breach => (Judged::NonConformant, "breaks the contract"),
                    _ => (
                        Judged::Inconclusive,
                        "could not be told against the contract",
                    ),
                };
                let noted = trace.check.iter().flat_map(|check| &check.steps);
                let noted = noted.filter(|noted| noted.at == at && noted.is == is);
                said.extend(noted.map(|noted| {
                    let of = noted.of.as_ref();
                    let of = of.map_or_else(String::new, |of| format!(" at {of}"));
                    let who = noted.who.as_ref();
                    let who = who.map_or_else(String::new, |who| format!(" for {who}"));
                    format!("{what}{of}{who}: {}", noted.says)
                }));
            }
        }
    }
    said
}

/// The facts with `effect` whose truth changed at the step `at`, each
/// with what it was and what it is.
fn moved(trace: &Trace, at: usize, effect: Effect) -> Vec<String> {
    let word = match effect {
        Effect::Commit => "commit",
        Effect::Irreversible => "irreversible change",
    };
    trace
        .bands
        .iter()
        .filter(|band| band.kind == BandKind::Truth)
        .flat_map(|band| &band.rows)
        .filter(|row| row.effect == Some(effect))
        .filter_map(|row| {
            let now = row.cells.get(at).filter(|cell| cell.changed)?;
            let was = at
                .checked_sub(1)
                .and_then(|before| row.cells.get(before))
                .map_or_else(|| "none".to_owned(), |cell| value(&cell.is));
            Some(format!("{word} of {}: {was} → {}", row.id, value(&now.is)))
        })
        .collect()
}

/// The messages lost at the step `at`, each with when it was sent and
/// the places it crossed between.
fn lost(trace: &Trace, at: usize) -> Vec<String> {
    let place = |lane: &str| {
        trace
            .bands
            .iter()
            .find(|band| band.id == lane)
            .and_then(|band| band.place.as_ref())
            .map(|place| place.id.as_str())
    };
    trace
        .messages
        .iter()
        .filter(|message| message.lost == Some(at))
        .map(|message| {
            let crossing = match (place(&message.from), place(&message.to)) {
                (Some(from), Some(to)) if message.crosses => format!(", crossing {from} → {to}"),
                _ => String::new(),
            };
            format!(
                "{} {} → {} lost, sent at step {}{crossing}",
                message.id, message.from, message.to, message.sent
            )
        })
        .collect()
}

/// What `so` says of each belief that turns so at the step `at`: one it
/// says something of there, and nothing of at the step before. It is
/// given the lane's id, the fact's and the belief.
fn turned(trace: &Trace, at: usize, so: impl Fn(&str, &str, &Is) -> Option<String>) -> Vec<String> {
    trace
        .bands
        .iter()
        .filter(|band| band.kind == BandKind::Lane)
        .flat_map(|band| band.rows.iter().map(move |row| (band, row)))
        .filter_map(|(band, row)| {
            let said = |step: usize| so(&band.id, &row.id, &row.cells.get(step)?.is);
            let before = at.checked_sub(1).and_then(said);
            said(at).filter(|_| before.is_none())
        })
        .collect()
}

/// A truth's or a state's cell, in a word.
fn value(is: &Is) -> String {
    match is {
        Is::Value { text } | Is::Agrees { text } | Is::Differs { text, .. } => text.clone(),
        Is::None | Is::Pending { .. } | Is::Unknown { .. } => "none".to_owned(),
    }
}

/// What an actor believes, as its cell says it; nothing for no belief.
fn belief(is: &Is) -> Option<String> {
    let waits = |word: &str, until: &Option<String>, why: &Option<String>, overdue: bool| {
        let mut said = word.to_owned();
        if let Some(until) = until {
            let _ = write!(said, " until {until}");
        }
        if overdue {
            said.push_str(", overdue");
        }
        if let Some(why) = why {
            let _ = write!(said, " ({why})");
        }
        said
    };
    match is {
        Is::None => None,
        Is::Value { text } => Some(format!("believes {text}")),
        Is::Agrees { text } => Some(format!("believes {text} (agrees)")),
        Is::Differs { text, truth } => Some(format!(
            "believes {text}; the truth is {}",
            truth.as_deref().unwrap_or("none")
        )),
        Is::Pending {
            until,
            why,
            overdue,
        } => Some(waits("pending", until, why, *overdue)),
        Is::Unknown {
            until,
            why,
            overdue,
        } => Some(waits("unknown", until, why, *overdue)),
    }
}

/// The references of `trace` that name what the Map does not have, each
/// once.
fn lacking(trace: &Trace) -> Vec<String> {
    let steps = trace.steps.iter().flat_map(|step| &step.see);
    let bands = trace.bands.iter().flat_map(|band| {
        band.see
            .iter()
            .chain(band.rows.iter().flat_map(|row| &row.see))
    });
    let mut seen = BTreeSet::new();
    bands
        .chain(steps)
        .filter(|link| link.missing)
        .filter(|link| seen.insert(link.text.clone()))
        .map(|link| link.text.clone())
        .collect()
}

/// What is at the step `at` of `trace`: the step, then each fact, those
/// that changed first, with its truth and under it what each actor
/// believes of it; or each variable, of a trace with no lanes.
fn at_step(trace: &Trace, at: usize) -> String {
    let step = &trace.steps[at];
    let mut text = format!("At step {at}, {}", step.label);
    if let Some(by) = &step.by {
        let _ = write!(text, " ({by})");
    }
    if let Some(time) = &step.time {
        let _ = write!(text, ", {}", time.text);
    }
    text.push(':');
    for said in &step.args {
        let _ = write!(text, "\n- with {}: {}", said.name, said.value);
    }
    let changed = |cells: &[Cell]| cells.get(at).is_some_and(|cell| cell.changed);
    let mut variables: Vec<_> = trace
        .bands
        .iter()
        .filter(|band| band.kind == BandKind::State)
        .flat_map(|band| &band.rows)
        .collect();
    variables.sort_by_key(|row| !changed(&row.cells));
    for row in variables {
        let _ = write!(
            text,
            "\n- {}: {}{}",
            row.id,
            row.cells
                .get(at)
                .map_or_else(String::new, |cell| value(&cell.is)),
            if changed(&row.cells) {
                " (changed)"
            } else {
                ""
            }
        );
    }
    // A fact is the truth's row of it, and each lane's; one the truth
    // never gives is its lanes' alone.
    let mut facts: Vec<&str> = Vec::new();
    for row in trace
        .bands
        .iter()
        .filter(|band| band.kind != BandKind::State)
        .flat_map(|band| &band.rows)
    {
        if !facts.contains(&row.id.as_str()) {
            facts.push(&row.id);
        }
    }
    let moved = |fact: &&str| {
        rows_of(trace, fact, BandKind::Truth)
            .chain(rows_of(trace, fact, BandKind::Lane))
            .any(|(_, row)| changed(&row.cells))
    };
    facts.sort_by_key(|fact| !moved(fact));
    for fact in facts {
        let truth = rows_of(trace, fact, BandKind::Truth).next();
        let named = truth
            .or_else(|| rows_of(trace, fact, BandKind::Lane).next())
            .map_or(fact, |(_, row)| row.name.as_str());
        let _ = if named == fact {
            write!(text, "\n- {fact}: ")
        } else {
            write!(text, "\n- {named} ({fact}): ")
        };
        match truth.and_then(|(_, row)| row.cells.get(at)) {
            Some(cell) => {
                let _ = write!(
                    text,
                    "the truth is {}{}",
                    value(&cell.is),
                    if cell.changed { ", changed here" } else { "" }
                );
            }
            None => text.push_str("the trace gives no truth of it"),
        }
        for (band, row) in rows_of(trace, fact, BandKind::Lane) {
            if let Some(cell) = row.cells.get(at)
                && let Some(belief) = belief(&cell.is)
            {
                let _ = write!(
                    text,
                    "\n  - {}: {belief}{}",
                    band.name,
                    if cell.changed { ", changed here" } else { "" }
                );
            }
        }
    }
    text
}

/// The rows of the bands of `kind` that are of `fact`, each with its band.
fn rows_of<'t>(
    trace: &'t Trace,
    fact: &'t str,
    kind: BandKind,
) -> impl Iterator<Item = (&'t Band, &'t Row)> {
    trace
        .bands
        .iter()
        .filter(move |band| band.kind == kind)
        .filter_map(move |band| Some((band, band.rows.iter().find(|row| row.id == fact)?)))
}

#[cfg(test)]
mod tests;
