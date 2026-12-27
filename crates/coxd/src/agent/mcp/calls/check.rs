//! `check_contract`: the agent's way to [`crate::contracts::check`], which the
//! command line reaches as `cox --check`. It writes files of the
//! project, and answers what the command line prints. What was checked is
//! shown on the stage: one trace at the step of its verdict, where the
//! page draws what the check wrote, a contract whose runs were all
//! checked, and the first run of a model that breaks the contract.

use std::path::{Path, PathBuf};

use serde_json::{Value, json};
use tokio::sync::mpsc::UnboundedSender;

use super::ask;
use crate::agent::mcp::ToolRequest;
use crate::contracts::check::{
    Answer, Baseline, Given, MutationAsked, Outcome, Refused, TraceAsked,
};

pub(super) const CHECK_CONTRACT: &str = "check_contract";
/// The key of a mutation's result that lists what failed without the
/// mutation.
const BASELINE_FAILED: &str = "baseline_failed";

pub(super) fn tool() -> Value {
    json!({
        "name": CHECK_CONTRACT,
        "description": "Checks the code against a contract of the project, and writes what it \
            found, as `cox --check` does from a test script or CI. Given a contract's name \
            alone, it checks all its runs, the traces of `contracts/<contract>/runs/`; given \
            one run as `<contract>/<run>`, or a trace of `traces`, that one. Each request of \
            the asking party is judged against the rule of the situation it was sent in, each \
            stay in an unknown situation against the contract's ways out of it: conformant, \
            non_conformant, or inconclusive when the trace does not show enough to tell. What \
            was found is written beside each trace, as `<trace>.check.json`, and is the \
            contract's evidence. With `history`, first takes JSON Lines histories in. Checking \
            a contract with `history` takes each file in as the run of its name, and deletes \
            the runs taken in before that are not among them, with their checks; what people \
            and other tools wrote is kept. A contract whose own `model` names a text of the \
            code, a definition of the model or an id of the Map that is not there, or a text \
            that is there more than once, is refused, each told with its pair; a check of one \
            run does not look at that. One of these instead, of a contract: `model` tries \
            it on its pattern's model or its own, before there is any code; `mutation` records what the \
            tests did with a guard broken; `test_helper` writes the helper that plays its \
            scenarios in the project's tests. Answers the verdict, a line for each thing \
            judged, and the files written or deleted, and shows the human what was checked; \
            for what cannot be checked, the problems, with nothing written.",
        "inputSchema": {
            "type": "object",
            "properties": {
                "name": {
                    "type": "string",
                    "description": "A contract, as `show_contract` takes it, or a trace, as \
                        `show_trace` does: `order` for all the runs of the contract, \
                        `order/normal` for one. With `history` and the name of a trace, the \
                        name to keep the history under.",
                },
                "history": {
                    "type": "array",
                    "items": { "type": "string" },
                    "description": "The files of JSON Lines histories to take in first, each \
                        from the chat's folder: one run each for a contract, and the parts of \
                        one history for a trace.",
                },
                "holds": {
                    "type": "array",
                    "items": { "type": "string" },
                    "description": "Of one trace: the invariants of the contract a model \
                        checker found to hold in it, by id: `<contract>:<id>` when the trace \
                        is bound to two contracts that both have the id.",
                },
                "violates": {
                    "type": "array",
                    "items": { "type": "string" },
                    "description": "The invariants it found violated, named as in `holds`.",
                },
                "model": {
                    "type": "boolean",
                    "description": "Of a contract that names a `pattern`: for each property \
                        and each scenario that tries it, whether a server that does what the \
                        contract says can still break the property. Of one with a `model` of \
                        its own: whether a run breaks each `val` that says a property, in \
                        its main module and in each of its `scenes`, and, where it holds, \
                        whether a run reaches each state `reaches` lists for it, or, of \
                        a state listed for a `scene`, in that module alone whether it \
                        holds there or not: one that none reaches is a warning, and no \
                        failure. And, for each switch \
                        of the model that a module gives `true` (a constant something \
                        holds only with, as `DEDUP implies …`), whether a `val` that \
                        holds there breaks with that switch alone given `false`: it \
                        says what each switch guards, and warns of one that nothing \
                        breaks without, which is no failure. Cox runs Quint (`quint` \
                        on the PATH, else the one `npx` fetches), which tries random runs, \
                        and writes a run of each in `contracts/<contract>/model/` in place \
                        of those before. Use it when a contract is drafted or a switch of \
                        its `world` changes. It is a sample and no proof, and shows nothing \
                        of the code, so it is no evidence. It may take a minute.",
                },
                "test_helper": {
                    "type": "string",
                    "description": "Of a contract that names a `pattern`: the TypeScript file \
                        to write its test helper to, from the chat's folder.",
                },
                "mutation": mutation_schema(),
            },
            "required": ["name"],
        },
    })
}

/// What the key `mutation` of the tool takes.
fn mutation_schema() -> Value {
    json!({
        "type": "object",
        "description": "The result of a mutation of the contract, recorded in \
            its `evidence.json` in place of the one Cox wrote before. Run the \
            tests without the break first, then with the guard the mutation \
            names broken.",
        "properties": {
            "id": {
                "type": "string",
                "description": "The id of one of the contract's `mutations`.",
            },
            "result": {
                "type": "string",
                "enum": ["killed", "survived", "not_run"],
                "description": "`killed` when a test failed; `survived` when \
                    none did, which says the guard is not tested; `not_run` \
                    when it could not be tried.",
            },
            "failed": {
                "type": "array",
                "items": { "type": "string" },
                "description": "The tests that failed under the mutation.",
            },
            (BASELINE_FAILED): {
                "type": "array",
                "items": { "type": "string" },
                "description": "The tests that failed with the mutation not \
                    applied: `[]` when the tests were run so and none failed. \
                    They are no evidence of the mutation, so they are recorded \
                    apart, and `killed` by such tests alone is refused. Leave \
                    it out when the tests were not run so.",
            },
            "diff": {
                "type": "string",
                "description": "The change that broke the guard, as a unified \
                    diff: its text, as `git diff` prints it. The page shows it.",
            },
        },
        "required": ["id", "result"],
    })
}

/// What is asked of a contract or a trace.
enum Asked {
    Check(TraceAsked),
    Model(String),
    TestHelper(String, PathBuf),
    Mutation(MutationAsked),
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

/// What `arguments` ask: a check, or one of what else a contract takes.
fn asked(arguments: &Value) -> Result<Asked, String> {
    let name = string(arguments, "name", "the name of a contract or a trace")?;
    let there = |key: &str| arguments.get(key).filter(|value| !value.is_null());
    let given = |key, holds| {
        let ids = strings(arguments, key)?.into_iter();
        Ok::<_, String>(ids.map(move |invariant| Given { invariant, holds }))
    };
    let model = match there("model") {
        None => false,
        Some(value) => value.as_bool().ok_or("model is to be true or false")?,
    };
    let others = ["history", "holds", "violates"];
    let checks = others.into_iter().filter(|key| there(key).is_some());
    let mut alone = vec!["test_helper", "mutation"];
    alone.retain(|key| there(key).is_some());
    alone.extend(model.then_some("model"));
    if let [mode, rest @ ..] = alone.as_slice()
        && let Some(with) = rest.iter().copied().chain(checks).next()
    {
        return Err(format!("{mode} is asked alone, not with {with}"));
    }
    if model {
        return Ok(Asked::Model(name));
    }
    if there("test_helper").is_some() {
        let file = string(arguments, "test_helper", "the file to write")?;
        return Ok(Asked::TestHelper(name, PathBuf::from(file)));
    }
    if let Some(result) = there("mutation") {
        return mutation(name, result).map(Asked::Mutation);
    }
    let history = strings(arguments, "history")?.into_iter();
    Ok(Asked::Check(TraceAsked {
        trace: name,
        history: history.map(PathBuf::from).collect(),
        given: given("holds", true)?
            .chain(given("violates", false)?)
            .collect(),
    }))
}

/// The result of a mutation of `contract`, as the key `mutation` says it.
fn mutation(contract: String, said: &Value) -> Result<MutationAsked, String> {
    if !said.is_object() {
        return Err("mutation is to be an object: its `id` and its `result`".to_owned());
    }
    let result = match string(said, "result", "killed, survived or not_run")?.as_str() {
        "killed" => Outcome::Killed,
        "survived" => Outcome::Survived,
        "not_run" => Outcome::NotRun,
        other => {
            return Err(format!(
                "result is killed, survived or not_run, not {other}"
            ));
        }
    };
    Ok(MutationAsked {
        contract,
        mutation: string(said, "id", "a mutation's id")?,
        result,
        failed: strings(said, "failed")?,
        baseline: match said.get(BASELINE_FAILED) {
            None | Some(Value::Null) => Baseline::NotTold,
            Some(_) => Baseline::Told(strings(said, BASELINE_FAILED)?),
        },
        diff: match said.get("diff") {
            None | Some(Value::Null) => None,
            Some(Value::String(diff)) => Some(diff.clone()),
            Some(_) => return Err("diff is to be a string: the text of a unified diff".to_owned()),
        },
    })
}

/// Why nothing was checked, with how a binding is written when it is for
/// want of one that fits.
fn refused(why: &Refused) -> String {
    if why.of_binding() {
        format!("{why}\n\n{}", crate::contracts::trace::BINDING)
    } else {
        why.to_string()
    }
}

/// Does what `arguments` ask in the chat's folder, and asks the stage to
/// show what was checked; an error, with nothing written or shown, for
/// what cannot be.
pub(super) async fn check_contract(
    arguments: &Value,
    cwd: &Path,
    requests: &UnboundedSender<ToolRequest>,
) -> Result<String, String> {
    let asked = asked(arguments)?;
    let folder = cwd.to_owned();
    let (said, shows) = tokio::task::spawn_blocking(move || done(&folder, asked))
        .await
        .map_err(|error| format!("the contract could not be checked: {error}"))?
        .map_err(|why| refused(&why))?;
    let Some((request, what)) = shows else {
        return Ok(said);
    };
    ask(requests, request)?;
    Ok(format!("{said}The stage shows the human {what}."))
}

/// What the stage is asked to show, and as what the agent is told it.
type Shows = Option<(ToolRequest, String)>;

/// Does what is `asked` in `folder`: the summary, and what there is to
/// show of it.
fn done(folder: &Path, asked: Asked) -> Result<(String, Shows), Refused> {
    let show_trace = |trace: &str, step| ToolRequest::ShowTrace {
        trace: trace.to_owned(),
        step,
    };
    Ok(match asked {
        Asked::Check(asked) => match crate::contracts::check::asked(folder, &asked)? {
            Answer::Run(run) => {
                let shown = "the trace, with the check under its banner".to_owned();
                (
                    run.to_string(),
                    Some((show_trace(&run.trace, run.at), shown)),
                )
            }
            Answer::Contract(all) => {
                let request = ToolRequest::ShowContract {
                    contract: all.contract.clone(),
                    at: None,
                };
                let shown = format!("the contract {}", all.contract);
                (all.to_string(), Some((request, shown)))
            }
        },
        Asked::Model(contract) => {
            let modelled = crate::contracts::check::model(folder, &contract)?;
            let breaks = modelled.shows();
            let shows = breaks.map(|trace| (show_trace(trace, None), format!("the trace {trace}")));
            (modelled.to_string(), shows)
        }
        Asked::TestHelper(contract, file) => {
            let wrote = crate::contracts::check::test_helper(folder, &contract, &file)?;
            (format!("{wrote}\n"), None)
        }
        Asked::Mutation(asked) => (
            crate::contracts::check::mutation(folder, &asked)?.to_string(),
            None,
        ),
    })
}

#[cfg(test)]
mod tests;
