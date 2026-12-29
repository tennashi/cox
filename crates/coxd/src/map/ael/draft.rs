//! A C4 map drafted from facts: Cox reads what a repository's files say
//! is there (see [`facts`]), works out by rule what is to be drawn of it
//! (see [`plan`]), takes from an agent only what the files cannot say,
//! as a small JSON (see [`meaning`]), and writes `.ael/` and `.cox/`
//! itself (see [`write`]), so that the map of a repository comes out the
//! same whoever asks for it. What the agent is told of all this is in
//! [`told`].

pub(crate) mod facts;
pub(crate) mod meaning;
pub(crate) mod plan;
pub(crate) mod told;
mod write;

#[cfg(test)]
pub(crate) use self::write::PACKAGE;

#[cfg(test)]
mod tests;

use std::path::Path;
use std::sync::{Mutex, PoisonError};

use serde_json::{Value, json};

use self::facts::Facts;
use self::meaning::Meaning;
use self::plan::{Plan, Refused};
use super::{AEL, COX, Workspace};

/// A map as it was drafted and written.
#[derive(Debug)]
pub(crate) struct Drafted {
    pub plan: Plan,
    /// The files written, each by its path from the repository's root.
    pub files: Vec<String>,
    /// What to tell the human of each box whose parts hang together.
    pub crowded: Vec<String>,
}

/// Why a map of the repository of `of` is not drafted: Git does not
/// say which of its files it tracks; it tracks a file of `.ael/` or of
/// `.cox/`, a specification somebody committed or staged; or one of the
/// two folders is there and is no earlier draft's (see
/// [`write::foreign`]). A draft Git does not track yet is drafted again.
///
/// Of a specification the project keeps, the last alone: Git keeps none
/// of that folder, and an `.ael/` the checkout has is neither read nor
/// written.
pub(crate) fn refused(of: &Workspace) -> Option<String> {
    if of.is_apart() {
        let within = format!("`{}`, where the project keeps it", of.spec().display());
        return write::foreign(of.spec(), &within);
    }
    let root = of.code();
    let asked = ["ls-files", "-z", "--cached", "--", AEL, COX];
    let tracked = match cox_git::git::bytes(root, &asked) {
        Ok(tracked) => tracked,
        Err(error) => {
            return Some(format!(
                "Git does not say which files of the repository it tracks, and `draft_map` \
                 writes only where it knows that it writes over nothing committed: {error}"
            ));
        }
    };
    let first = tracked.split(|byte| *byte == 0).next().unwrap_or_default();
    if first.is_empty() {
        return write::foreign(root, "the repository");
    }
    Some(format!(
        "Git tracks files of `{AEL}/` or `{COX}/` in the repository, as `{}`, and `draft_map` \
         only drafts a specification nobody committed or staged yet: change this one with the \
         prompt `make_map`, which keeps the ids a contract names",
        String::from_utf8_lossy(first)
    ))
}

/// The plan of the repository in `root` as `meaning`, the agent's JSON,
/// says, with `defaults` for a name the meaning lacks.
///
/// # Errors
///
/// What is wrong with the meaning, each a sentence the agent can act
/// on, with the plan as it stands.
pub(crate) fn planned(
    facts: &Facts,
    root: &Path,
    meaning: &Value,
    defaults: bool,
) -> Result<Plan, Refused> {
    let meaning = Meaning::parse(meaning).map_err(|problem| Refused {
        problems: vec![problem],
        plan: None,
    })?;
    let read = |path: &str| std::fs::read_to_string(root.join(path)).ok();
    Plan::of(facts, &meaning, defaults, &read)
}

/// Drafts the map of the repository of `of` as `meaning` says, and
/// writes its `.ael/` and `.cox/`.
///
/// # Errors
///
/// What the agent is told is wrong: why the repository is refused or
/// what is wrong with the meaning, with nothing written then, or why
/// the files were not all written.
pub(crate) fn drafted(of: &Workspace, meaning: &Value, defaults: bool) -> Result<Drafted, String> {
    // The chats of a repository's worktrees draft into the one folder
    // their project keeps, and a draft is staged under names of its own.
    static DRAFTING: Mutex<()> = Mutex::new(());
    let _one = DRAFTING.lock().unwrap_or_else(PoisonError::into_inner);
    if let Some(why) = refused(of) {
        return Err(why);
    }
    let root = of.code();
    let facts = Facts::of(root);
    let plan =
        planned(&facts, root, meaning, defaults).map_err(|refused| told::problems(&refused))?;
    let files = write::files(&facts, &plan);
    write::write(of.spec(), &files).map_err(|error| format!("the map was not written: {error}"))?;
    Ok(Drafted {
        crowded: told::crowded(&facts, &plan),
        plan,
        files: files.into_keys().collect(),
    })
}

/// The facts of the repository of `of` and the plan the rules alone
/// make of them, as JSON, for measuring.
pub(crate) fn measured(of: &Workspace) -> Value {
    let root = of.code();
    let facts = Facts::of(root);
    let plan = planned(&facts, root, &json!({}), true);
    let plan = plan.map_err(|refused| json!({ "problems": refused.told() }));
    json!({ "facts": facts, "plan": plan })
}

/// What the tool answers without a meaning: the facts of the repository
/// of `of`, with what the rules alone make of them.
pub(crate) fn asked(of: &Workspace) -> String {
    let root = of.code();
    let facts = Facts::of(root);
    let plan = planned(&facts, root, &json!({}), true);
    told::facts(&facts, &plan)
}
