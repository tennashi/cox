//! The projects as the standing thread's agent is told them ([`brief`]):
//! each with what it is, its open pull requests and its chats at work or
//! asking; and which of them a chat the thread opens is of
//! ([`project_named`]).

use std::fmt::Write as _;
use std::time::Instant;

use super::super::wire::ProjectPull;
use super::super::{Project, Slot};
use super::asked;
use super::glance::Glances;
use crate::chats::chat::conversation::State;
use crate::project::github::{CheckState, Mergeable, PullState, Review, Status};

/// How many of a project's open pull requests the agent is told, at most,
/// the last seen.
const PULLS_TOLD: usize = 10;

/// How many of a project's chats at work or asking the agent is told, at
/// most, the last the list shows.
const BUSY_TOLD: usize = 10;

/// How many of a pull request's checks that failed the agent is told by
/// name, at most.
const FAILED_TOLD: usize = 3;

/// The projects the thread's agent is told, and opens chats in, each
/// with its place among `projects`: those the human has, neither put away
/// nor deleted, Cox's own left out.
pub(super) fn told_of(projects: &[Project]) -> impl Iterator<Item = (usize, &Project)> {
    projects
        .iter()
        .enumerate()
        .filter(|(_, project)| project.id.is_some() && !project.archived && !project.deleted)
}

/// The project a chat the thread opens is of, by its place among
/// `projects`: the one it names as `named`, of those it was told (see
/// [`brief`]); or why it opens in none, with the names there are. It has
/// to name one: it is in no project a chat of its could open in.
pub(in crate::daemon) fn project_named(
    projects: &[Project],
    named: Option<&str>,
) -> Result<usize, String> {
    let told: Vec<&str> = told_of(projects)
        .map(|(_, project)| project.name.as_str())
        .collect();
    if told.is_empty() {
        return Err(
            "The human has no project yet, so there is none to open a chat in: tell them so."
                .to_owned(),
        );
    }
    let there = format!("The projects are: {}.", told.join(", "));
    let Some(named) = named.map(str::trim).filter(|named| !named.is_empty()) else {
        return Err(format!(
            "Say which project the chat opens in, by its name, as `project`. {there}"
        ));
    };
    let of_the_name: Vec<(usize, &Project)> = told_of(projects)
        .filter(|(_, project)| project.name == named)
        .collect();
    match of_the_name[..] {
        [(index, _)] => Ok(index),
        [] => Err(format!("No project is named \"{named}\". {there}")),
        _ => Err(format!(
            "{} projects are named \"{named}\", in {}: ask the human which they mean, and to \
             name them apart. {there}",
            of_the_name.len(),
            of_the_name
                .iter()
                .map(|(_, project)| project.folder.display().to_string())
                .collect::<Vec<_>>()
                .join(" and "),
        )),
    }
}

/// How the open pull request that stands as `status` is told: a draft,
/// how its checks stand together, with the names of those that failed,
/// what its reviews decided, and that it conflicts with its base; each
/// only when Cox read it.
fn pull_stands(status: &Status) -> String {
    let mut stands: Vec<String> = Vec::new();
    if status.state == PullState::Draft {
        stands.push("a draft".to_owned());
    }
    match status.checks() {
        Some(CheckState::Pending) => stands.push("CI runs".to_owned()),
        Some(CheckState::Passed) => stands.push("CI passed".to_owned()),
        Some(CheckState::Failed) => {
            let failed: Vec<&str> = status
                .checks
                .iter()
                .filter(|check| check.state == CheckState::Failed)
                .map(|check| check.name.as_str())
                .collect();
            let mut told = format!(
                "CI failed: {}",
                failed[..failed.len().min(FAILED_TOLD)].join(", ")
            );
            if failed.len() > FAILED_TOLD {
                let _ = write!(told, " and {} more", failed.len() - FAILED_TOLD);
            }
            stands.push(told);
        }
        Some(CheckState::Skipped) | None => {}
    }
    match status.review {
        Some(Review::Approved) => stands.push("approved".to_owned()),
        Some(Review::ChangesRequested) => stands.push("changes requested".to_owned()),
        Some(Review::Required) => stands.push("waits for a review".to_owned()),
        None => {}
    }
    if status.mergeable == Mergeable::Conflicting {
        stands.push("conflicts with its base".to_owned());
    }
    stands.join(", ")
}

/// All of what the chat of `slot` asks the human, while it waits on them,
/// as the thread's agent is told it under the chat's project, to relay
/// (see [`asked::told`]): nothing of a chat Cox does not follow here.
fn chat_asks(slot: &Slot) -> Option<String> {
    let (at, entry) = slot.chat.as_ref()?.conversation().asks_now()?;
    Some(format!(
        "  the chat \"{}\" (chat {}) {}",
        slot.name,
        slot.kept?.number(),
        asked::told(at, entry).replace('\n', "\n  ")
    ))
}

/// How a chat of `slot` stands at `now`, as the thread's agent is told
/// it: it asks the human, or is at work, as its turn runs or what it ran
/// in the background does; or neither.
fn chat_stands(slot: &Slot, now: Instant) -> Option<&'static str> {
    if slot.state == State::Asking {
        Some("asks the human")
    } else if slot.at_work(now) {
        Some("at work")
    } else {
        None
    }
}

/// What the thread's agent, whose chat goes by the key `thread`, is told
/// of the projects at `now`, to tell which a line is about and what goes
/// on in each: each the human has, neither put away nor deleted, Cox's
/// own left out, with its folder, what it is, or else what `glances` has
/// of it, the folder of its wiki when it has one, the open pull requests
/// Cox follows, as it last read them,
/// and its chats at work or asking the human, each by its title, which
/// is what the human sees of it and so what the agent names it by to
/// them, then the number `read_chat` takes, or that it has none of
/// either, and all of what each that asks asks ([`chat_asks`]); then the
/// chats it opened that are not marked done.
pub(super) fn brief(
    projects: &[Project],
    chats: &[Slot],
    pulls: &[ProjectPull],
    glances: &Glances,
    thread: u64,
    now: Instant,
) -> String {
    let mut told = String::new();
    for (index, project) in told_of(projects) {
        let _ = writeln!(told, "- {}, in {}", project.name, project.folder.display());
        if let Some(about) = project.about.as_deref().map(str::trim)
            && !about.is_empty()
        {
            let _ = writeln!(told, "  about: {about}");
        } else if let Some(glance) = glances.read.get(&project.folder) {
            if let Some(readme) = &glance.readme {
                let _ = writeln!(told, "  its README starts: {readme}");
            }
            if !glance.commits.is_empty() {
                let commits: Vec<String> = glance
                    .commits
                    .iter()
                    .map(|subject| format!("\"{subject}\""))
                    .collect();
                let _ = writeln!(told, "  last commits: {}", commits.join("; "));
            }
        }
        let wiki = project.folder.join(crate::kept::wiki::PROJECT_WIKI);
        if wiki.is_dir() {
            let _ = writeln!(told, "  wiki: {}", wiki.display());
        }
        let open: Vec<String> = pulls
            .iter()
            .filter(|pull| pull.project == index)
            .filter_map(|pull| {
                let status = pull.status.as_ref()?;
                matches!(status.state, PullState::Open | PullState::Draft).then(|| {
                    let mut told = format!(
                        "{}#{} \"{}\"",
                        pull.pull.repo, pull.pull.number, status.title
                    );
                    let stands = pull_stands(status);
                    if !stands.is_empty() {
                        let _ = write!(told, " ({stands})");
                    }
                    told
                })
            })
            .collect();
        let from = open.len().saturating_sub(PULLS_TOLD);
        let _ = writeln!(
            told,
            "  open pull requests: {}",
            if open.is_empty() {
                "none that Cox follows".to_owned()
            } else {
                open[from..].join("; ")
            }
        );
        let busy: Vec<(String, Option<String>)> = chats
            .iter()
            .filter(|slot| slot.project == index && slot.resolved.is_none())
            .filter_map(|slot| {
                let stands = chat_stands(slot, now)?;
                Some((
                    format!("\"{}\" (chat {}, {stands})", slot.name, slot.kept?.number()),
                    chat_asks(slot),
                ))
            })
            .collect();
        let from = busy.len().saturating_sub(BUSY_TOLD);
        let (busy, asks): (Vec<String>, Vec<Option<String>>) = busy.into_iter().skip(from).unzip();
        let _ = writeln!(
            told,
            "  chats at work or asking: {}",
            if busy.is_empty() {
                "none".to_owned()
            } else {
                busy.join("; ")
            }
        );
        for asks in asks.into_iter().flatten() {
            let _ = writeln!(told, "{asks}");
        }
    }
    if told.is_empty() {
        told.push_str("The human has no project yet.\n");
    }
    let opened: Vec<String> = chats
        .iter()
        .filter(|slot| slot.parent == Some(thread) && slot.resolved.is_none())
        .filter_map(|slot| {
            Some(format!(
                "- \"{}\", in {} (chat {}, {})\n",
                slot.name,
                projects.get(slot.project)?.name,
                slot.kept?,
                chat_stands(slot, now).unwrap_or("not at work"),
            ))
        })
        .collect();
    if !opened.is_empty() {
        told.push_str("Chats you opened, not marked done:\n");
        told.extend(opened);
    }
    told
}
