//! `check_trace`, `record_mutation` and `check_model`: the agent's way
//! to [`crate::check`], which the command line reaches as `cox --check`.
//! Each writes files of the project, and answers what the command line
//! prints. A trace checked is shown on the stage at the step of its
//! verdict, where the page draws what the check wrote, and so is the
//! first run of a model that breaks the contract.

use std::path::{Path, PathBuf};

use serde_json::{Value, json};
use tokio::sync::mpsc::UnboundedSender;

use super::ask;
use crate::agent::mcp::ToolRequest;
use crate::check::{Baseline, Given, MutationAsked, Outcome, TraceAsked};

pub(super) const CHECK_TRACE: &str = "check_trace";
pub(super) const RECORD_MUTATION: &str = "record_mutation";
pub(super) const CHECK_MODEL: &str = "check_model";
/// The argument of `record_mutation` that lists what failed without the
/// mutation.
const BASELINE_FAILED: &str = "baseline_failed";

pub(super) fn check_trace_tool() -> Value {
    json!({
        "name": CHECK_TRACE,
        "description": "Checks a trace of the project against the contract its `contract` \
            key names, and writes what it found. Each request of the asking party is \
            judged against the rule of the situation it was sent in, each stay in an \
            unknown situation against the contract's ways out of it: conformant, \
            non_conformant, or inconclusive when the trace does not show enough to tell. \
            A trace whose `contract` is a list of bindings is checked for each asking \
            party, and its verdict is the strictest of theirs. \
            Writes the records of `cox check` into `contracts/<contract>.evidence.json`, \
            leaving every other record as it is, and `traces/<trace>.check.json`, then \
            shows the human the trace at the step of the verdict, where the page says \
            the verdict and marks the steps. With `history`, first takes a JSON Lines \
            history in as the trace: a header line, then a step a line, in one file or \
            one for each process. The same check again changes no file. It is what `cox \
            --check` does from a test script or CI. Answers the verdict, for each binding \
            of several its own, a line for each \
            thing judged, and the files written; for a trace whose binding is missing or \
            does not fit, the problems and how a binding is written, with nothing \
            written.",
        "inputSchema": {
            "type": "object",
            "properties": {
                "trace": {
                    "type": "string",
                    "description": "The trace's name, as `show_trace` takes it. With \
                        `history`, the name to keep the history under.",
                },
                "history": {
                    "type": "array",
                    "items": { "type": "string" },
                    "description": "The files of a JSON Lines history to take in as the \
                        trace first, each from the chat's folder.",
                },
                "holds": {
                    "type": "array",
                    "items": { "type": "string" },
                    "description": "The invariants of the contract a model checker found \
                        to hold in this run, by id: `<contract>:<id>` when the trace is \
                        bound to two contracts that both have the id.",
                },
                "violates": {
                    "type": "array",
                    "items": { "type": "string" },
                    "description": "The invariants it found violated, named as in `holds`.",
                },
            },
            "required": ["trace"],
        },
    })
}

pub(super) fn record_mutation_tool() -> Value {
    json!({
        "name": RECORD_MUTATION,
        "description": "Records the result of a mutation of a contract in \
            `contracts/<contract>.evidence.json`, as a record of `cox check` at the \
            commit checked out: run the tests with the guard the mutation names broken, \
            then say whether one failed. `killed` when a test failed, with the tests in \
            `failed`; `survived` when none did, which says the guard is not tested; \
            `not_run` when it could not be tried. Run the tests without the break first, \
            and give those that failed there as `baseline_failed`, `[]` when none did: a \
            test that fails without the break too is no evidence of the mutation, so it \
            is recorded apart, and `killed` by such tests alone is refused, with nothing \
            written. Without `baseline_failed` the record says that the baseline was not \
            told. Give the change that broke the guard as `diff`, what `git diff` prints \
            with it made: the record keeps it, and the page shows it. Replaces the record of \
            that mutation `cox check` wrote before, and leaves every other record as it is.",
        "inputSchema": {
            "type": "object",
            "properties": {
                "contract": {
                    "type": "string",
                    "description": "The contract's name, as `show_contract` takes it.",
                },
                "mutation": {
                    "type": "string",
                    "description": "The id of one of the contract's `mutations`.",
                },
                "result": {
                    "type": "string",
                    "enum": ["killed", "survived", "not_run"],
                },
                "failed": {
                    "type": "array",
                    "items": { "type": "string" },
                    "description": "The tests that failed under the mutation.",
                },
                (BASELINE_FAILED): {
                    "type": "array",
                    "items": { "type": "string" },
                    "description": "The tests that failed with the mutation not applied: \
                        `[]` when the tests were run so and none failed. Leave it out when \
                        they were not run so.",
                },
                "diff": {
                    "type": "string",
                    "description": "The change that broke the guard, as a unified diff: its \
                        text, as `git diff` prints it.",
                },
            },
            "required": ["contract", "mutation", "result"],
        },
    })
}

pub(super) fn check_model_tool() -> Value {
    json!({
        "name": CHECK_MODEL,
        "description": "Tries a contract that names a `pattern` on the pattern's model, \
            before there is any code: for each property of the contract and each scenario \
            that tries it, whether a server that does what the contract says can still \
            break the property. Cox runs Quint (`quint` on the PATH, else the one `npx` \
            fetches), which tries random runs, and writes a run of each as the trace \
            `<contract>-model-<property>-<scenario>`: one that breaks the property, or one \
            in which the same happened and nothing broke. Use it when a contract is drafted \
            or a switch of its `world` changes. It is a sample and no proof, and it shows \
            nothing of the code, so it writes no evidence: runs of the code are checked \
            with `check_trace`. It may take a minute. Answers a line for each, and the \
            files written, and shows the human the first trace that breaks, if one does. It \
            is what `cox --check <contract> --model` does.",
        "inputSchema": {
            "type": "object",
            "properties": {
                "contract": {
                    "type": "string",
                    "description": "The contract's name, as `show_contract` takes it.",
                },
            },
            "required": ["contract"],
        },
    })
}

/// The string `key` of `arguments`, which is to be there.
fn string(arguments: &Value, key: &str, what: &str) -> Result<String, String> {
    arguments
        .get(key)
        .and_then(Value::as_str)
        .map(str::to_owned)
        .ok_or_else(|| format!("{key} is required: {what}, as a string"))
}

/// The strings `key` of `arguments` lists, none when it is not there.
fn strings(arguments: &Value, key: &str) -> Result<Vec<String>, String> {
    let wrong = || format!("{key} is to be a list of strings");
    match arguments.get(key) {
        None | Some(Value::Null) => Ok(Vec::new()),
        Some(Value::Array(all)) => all
            .iter()
            .map(|one| one.as_str().map(str::to_owned).ok_or_else(wrong))
            .collect(),
        Some(_) => Err(wrong()),
    }
}

/// Checks the trace `arguments` name in the chat's folder, and asks the
/// stage to show it at the step of the verdict; an error, with nothing
/// written or shown, for a trace that cannot be checked.
pub(super) async fn check_trace(
    arguments: &Value,
    cwd: &Path,
    requests: &UnboundedSender<ToolRequest>,
) -> Result<String, String> {
    let given = |key, holds| {
        let ids = strings(arguments, key)?;
        let given = ids
            .into_iter()
            .map(move |invariant| Given { invariant, holds });
        Ok::<_, String>(given)
    };
    let asked = TraceAsked {
        trace: string(arguments, "trace", "a trace's name")?,
        history: strings(arguments, "history")?
            .into_iter()
            .map(PathBuf::from)
            .collect(),
        given: given("holds", true)?
            .chain(given("violates", false)?)
            .collect(),
    };
    let folder = cwd.to_owned();
    let checked = tokio::task::spawn_blocking(move || crate::check::trace(&folder, &asked))
        .await
        .map_err(|error| format!("the trace could not be checked: {error}"))?
        .map_err(|why| {
            if why.of_binding() {
                format!("{why}\n\n{}", crate::trace::BINDING)
            } else {
                why.to_string()
            }
        })?;
    ask(
        requests,
        ToolRequest::ShowTrace {
            trace: checked.trace.clone(),
            step: checked.at,
        },
    )?;
    Ok(format!(
        "{checked}The stage shows the human the trace, with the check under its banner."
    ))
}

/// Records the mutation's result `arguments` say in the evidence of the
/// contract they name.
pub(super) async fn record_mutation(arguments: &Value, cwd: &Path) -> Result<String, String> {
    let result = match string(arguments, "result", "killed, survived or not_run")?.as_str() {
        "killed" => Outcome::Killed,
        "survived" => Outcome::Survived,
        "not_run" => Outcome::NotRun,
        other => {
            return Err(format!(
                "result is killed, survived or not_run, not {other}"
            ));
        }
    };
    let asked = MutationAsked {
        contract: string(arguments, "contract", "a contract's name")?,
        mutation: string(arguments, "mutation", "a mutation's id")?,
        result,
        failed: strings(arguments, "failed")?,
        baseline: match arguments.get(BASELINE_FAILED) {
            None | Some(Value::Null) => Baseline::NotTold,
            Some(_) => Baseline::Told(strings(arguments, BASELINE_FAILED)?),
        },
        diff: match arguments.get("diff") {
            None | Some(Value::Null) => None,
            Some(Value::String(diff)) => Some(diff.clone()),
            Some(_) => return Err("diff is to be a string: the text of a unified diff".to_owned()),
        },
    };
    let folder = cwd.to_owned();
    let recorded = tokio::task::spawn_blocking(move || crate::check::mutation(&folder, &asked))
        .await
        .map_err(|error| format!("the result could not be recorded: {error}"))?
        .map_err(|why| why.to_string())?;
    Ok(recorded.to_string())
}

/// Tries the model of the contract `arguments` name, and asks the stage
/// to show the first run in which a fault breaks it.
pub(super) async fn check_model(
    arguments: &Value,
    cwd: &Path,
    requests: &UnboundedSender<ToolRequest>,
) -> Result<String, String> {
    let contract = string(arguments, "contract", "a contract's name")?;
    let folder = cwd.to_owned();
    let modelled = tokio::task::spawn_blocking(move || crate::check::model(&folder, &contract))
        .await
        .map_err(|error| format!("the model could not be tried: {error}"))?
        .map_err(|why| why.to_string())?;
    let Some(trace) = modelled.breaks() else {
        return Ok(modelled.to_string());
    };
    ask(
        requests,
        ToolRequest::ShowTrace {
            trace: trace.to_owned(),
            step: None,
        },
    )?;
    Ok(format!(
        "{modelled}The stage shows the human the trace {trace}."
    ))
}

#[cfg(test)]
mod tests;
