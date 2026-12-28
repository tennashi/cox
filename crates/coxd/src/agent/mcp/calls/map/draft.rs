//! The tool `draft_map`, which drafts the C4 map of a repository from
//! what its files say (see [`crate::map::ael::draft`]), and the prompt of
//! the same name that has an agent use it; with the same from a shell,
//! for the example program `draft_map`.

use std::collections::BTreeSet;
use std::path::Path;

use serde_json::{Value, json};

use super::{TO_SETTLE, drift, unused};
use crate::chats::workflow;
use crate::contracts::named::Project;
use crate::map::ael::Workspace;

/// The tool that drafts the map of a repository, and the prompt of the
/// same name that has the agent use it.
pub(in crate::agent::mcp::calls) const DRAFT_MAP: &str = "draft_map";

/// The tool that drafts the first map of a repository, as the agent
/// learns of it.
pub(in crate::agent::mcp::calls) fn tool() -> Value {
    json!(
    {
        "name": DRAFT_MAP,
        "description": "Drafts the C4 map of the repository the chat is in, for one whose \
            `.ael/` nobody committed yet: Cox reads what the repository's files say is there, its \
            packages, programs, deployments, stores and the systems outside it calls, works \
            out by rule which of them is a box, which code each owns and which parts it has, \
            one for each module of its source, and writes `.ael/` and `.cox/` itself, so you \
            write no KCL. Call it with no `meaning` first: it \
            answers every candidate with its role by rule and why, and the form of the \
            meaning. Read the documents it names and the code, then call it with the \
            `meaning`: what the rules have wrong, and what no file says, as who uses the \
            system and what each box is called and is for. It answers what is wrong with \
            the meaning, and writes nothing, until nothing is; then it writes the \
            specification and answers what it wrote and what `ael check` found. Call it \
            again with another meaning to write over the draft. Show the map with \
            `show_map` after. A specification Git tracks, or one somebody wrote by \
            hand, is not written over: it is changed with the prompt `make_map` instead.",
        "inputSchema": {
            "type": "object",
            "properties": {
                "meaning": {
                    "type": "object",
                    "description": "What the files cannot say, in the form the tool answers \
                        when called without it: the roles to change, each with why, and the \
                        titles and statements of the system, its containers, their parts, its \
                        stores, the people and the systems outside, the boxes the rules \
                        left whole that are to be split into parts, and the lines between \
                        parts that the rules did not see. The whole meaning each \
                        time.",
                },
            },
        },
    })
}

/// The prompt `draft_map`, as `prompts/list` lists it: the prompt that
/// has the agent make the C4 map of a repository with the human from
/// what the tool of its name reads of it. Its text is
/// [`workflow::MAP_DRAFT`], with `{around}` for its argument.
pub(in crate::agent::mcp::calls) fn prompt() -> Value {
    json!({
        "name": DRAFT_MAP,
        "title": "Draft the C4 map from the repository's facts",
        "description": "Has the agent ask Cox what the repository's files say is there, \
            settle with you the system, who uses it and what is around it, and answer Cox \
            only what the files cannot say: Cox writes `.ael/` and `.cox/` itself, and \
            checks them.",
        "arguments": [
            {
                "name": "around",
                "description": "Who uses the system and what is around it, as you know it \
                    already, as \"store staff, customers, the card network\"; settled with \
                    you when not given.",
            },
        ],
    })
}

/// The prompt `draft_map`, as `prompts/get` answers it, with its
/// `arguments` filled in.
pub(in crate::agent::mcp::calls) fn asked(arguments: &Value, cwd: &Path) -> Result<Value, String> {
    asked_in(Some(crate::settings::workflow().as_path()), arguments, cwd)
}

/// As [`asked`], with the human's workflow in `workflow`.
pub(in crate::agent::mcp::calls) fn asked_in(
    workflow: Option<&Path>,
    arguments: &Value,
    cwd: &Path,
) -> Result<Value, String> {
    let around = super::super::argument(arguments, "around", TO_SETTLE)?;
    let text = workflow::MAP_DRAFT.say_in(workflow, &[("around", around)]);
    let text = format!("{}\n\n{}", text.trim_end(), super::ael_told(cwd));
    Ok(json!({
        "description": "Draft the C4 map from the repository's facts",
        "messages": [{
            "role": "user",
            "content": { "type": "text", "text": text },
        }],
    }))
}

/// The repository the folder `cwd` is in: the nearest folder at or
/// above it with `.git`.
pub(super) fn repository(cwd: &Path) -> Result<&Path, String> {
    let found = cwd.ancestors().find(|folder| folder.join(".git").exists());
    found.ok_or_else(|| {
        format!(
            "{} is in no Git repository: draft_map drafts the map of the repository the \
             chat is in",
            cwd.display()
        )
    })
}

/// What `ael check` finds of the specification just written, `of`, and
/// what Cox leaves out of its map, in the words `show_map` tells them
/// in.
fn checked(of: &Workspace) -> String {
    let read = of.read();
    match &read.bundle {
        Ok(bundle) => {
            let files = crate::map::ael::map::files_of(of.code());
            let map =
                crate::map::ael::map::generated(bundle, &files, &crate::map::ael::Shown::default());
            let found = drift(&map, crate::map::ael::AEL, &BTreeSet::new());
            format!("{found}{}", unused(&bundle.problems))
        }
        Err(problems) => format!(
            "\nThe specification Cox wrote, {}, does not read, which is a fault of \
             draft_map and none of the meaning; tell the human:\n{}",
            crate::map::ael::AEL,
            problems.join("\n")
        ),
    }
}

/// What `draft_map` answers for the repository in `root`: without a
/// `meaning`, its facts and the form of the meaning; with one, what was
/// written and what the check found, with `defaults` for the names the
/// meaning lacks. Each answer, a refusal too, ends with where the
/// specification is (see [`Project::ael_told`]), which is not the
/// checkout of a chat whose project keeps it.
fn drafted(root: &Path, meaning: Option<&Value>, defaults: bool) -> Result<String, String> {
    use crate::map::ael::draft;
    let project = Project::of(root);
    let of = project.own_ael();
    let told = || {
        if let Some(why) = draft::refused(&of) {
            return Err(why);
        }
        let Some(meaning) = meaning else {
            return Ok(draft::asked(&of));
        };
        let drafted = draft::drafted(&of, meaning, defaults)?;
        Ok(format!(
            "{}{}",
            draft::told::written(&drafted),
            checked(&of)
        ))
    };
    let placed = |told: String| format!("{told}\n\n{}", project.ael_told());
    told().map(placed).map_err(placed)
}

/// Drafts the map of the repository the chat's folder `cwd` is in, as
/// `arguments` say, and answers what the agent is to know of it.
pub(in crate::agent::mcp::calls) async fn draft_map(
    arguments: &Value,
    cwd: &Path,
) -> Result<String, String> {
    let meaning = match arguments.get("meaning") {
        None | Some(Value::Null) => None,
        Some(meaning) if meaning.is_object() => Some(meaning.clone()),
        Some(_) => {
            return Err(
                "meaning is to be an object, in the form draft_map answers when \
                        called without it"
                    .to_owned(),
            );
        }
    };
    let root = repository(cwd)?.to_owned();
    tokio::task::spawn_blocking(move || drafted(&root, meaning.as_ref(), false))
        .await
        .map_err(|error| format!("the map was not drafted: {error}"))?
}

/// Drafts a map from a shell, as `arguments` say: `facts <repo>` for
/// what the tool answers without a meaning, `facts <repo> --json` for
/// the facts and the plan the rules alone make, to measure, or `write
/// <repo> <meaning.json> [--defaults]` for what it answers with one.
///
/// # Errors
///
/// How it is used, when the arguments say none of these, or what the
/// tool answers as an error.
pub fn draft_map_in_shell(arguments: &[String]) -> Result<String, String> {
    let arguments: Vec<&str> = arguments.iter().map(String::as_str).collect();
    // `ael` is run in the repository's folder, so a path from the
    // shell's is made whole first.
    let whole = |root: &str| {
        std::path::absolute(root).map_err(|error| format!("{root} is no path: {error}"))
    };
    match arguments[..] {
        ["facts", root] => drafted(&whole(root)?, None, false),
        ["facts", root, "--json"] => serde_json::to_string_pretty(
            &crate::map::ael::draft::measured(&Project::of(&whole(root)?).own_ael()),
        )
        .map_err(|error| error.to_string()),
        ["write", root, meaning] | ["write", root, meaning, "--defaults"] => {
            let text = std::fs::read_to_string(meaning)
                .map_err(|error| format!("{meaning} was not read: {error}"))?;
            let meaning: Value = serde_json::from_str(&text)
                .map_err(|error| format!("{meaning} is no JSON: {error}"))?;
            drafted(&whole(root)?, Some(&meaning), arguments.len() == 4)
        }
        _ => Err(
            "usage: draft_map facts <repo> [--json] | write <repo> <meaning.json> \
                  [--defaults]"
                .to_owned(),
        ),
    }
}

#[cfg(test)]
mod tests;
