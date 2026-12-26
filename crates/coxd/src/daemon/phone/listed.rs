//! The projects and chats, as a phone's page is told them: of the
//! [`Listing`] the window is told, what the page reads, and what it asks
//! coxd again by, and no more.
//!
//! The window's list holds, of each chat, all its agent was set up with,
//! as the context the chat that opened it handed it, and what the agent
//! spent, which changes with each thing it says: most of the list's
//! bytes, and most of its changes, of which the page shows nothing. A
//! phone would wait for them on the tailnet, ahead of the conversation
//! it opened. What the page shows of what is left out here, as what a
//! chat spent, it asks for with what goes on (see [`crate::activity`]).
//!
//! The list goes with a tag of what it says, which the page names as it
//! follows the chats again, `&listed=<tag>` on `/events`, as each time it
//! opens a chat: a page that holds the list as it is, is not told it
//! again.

use std::path::Path;

use cox_core::goal::Goal;
use cox_core::store::{BookedWake, ChatId, Habit, ProjectId, Resolved, TurnEnd};
use serde::Serialize;
use sha2::{Digest as _, Sha256};

use super::super::wire::{
    AgentRow, Background, ChatRow, Listing, Pill, ProjectRow, PullRow, Queued as QueuedRow,
    StandingRow,
};
use crate::chat::conversation::{self, State};
use crate::chat::sketch::Sketch;
use crate::needs::{Needs, Stands};

/// The list, as the page is told it, under the names the window's goes
/// by.
#[derive(Serialize)]
struct Listed<'a> {
    projects: Vec<Project<'a>>,
    chats: Vec<Chat<'a>>,
    archived: Vec<Chat<'a>>,
    agents: &'a [AgentRow],
    /// The standing thread, once it was made: what the page's first tab
    /// draws its head from. Its conversation comes as a chat's does.
    #[serde(skip_serializing_if = "Option::is_none")]
    standing: Option<Standing<'a>>,
}

/// The standing thread, as the page shows it: what it reads of a chat's
/// row to show a conversation, and its pill, as `pill` and, beside it,
/// what that pill has: `found` and `reported`, or `next`.
#[derive(Serialize)]
struct Standing<'a> {
    key: u64,
    kept: ChatId,
    name: &'a str,
    open: bool,
    again: bool,
    state: State,
    agent: &'a str,
    #[serde(flatten)]
    pill: Pill,
    /// The line a wake's reply ends with when it found nothing: the page
    /// draws such a wake as one row.
    quiet: &'static str,
    /// The wakes it booked that did not go yet, for the page to list and
    /// take back.
    #[serde(skip_serializing_if = "<[_]>::is_empty")]
    wakes: &'a [BookedWake],
    /// The human's habits, for the page to list, change and remove.
    #[serde(skip_serializing_if = "<[_]>::is_empty")]
    habits: &'a [Habit],
    /// Its queue, for the page to count and list: the chats whose word
    /// it did not tell the human yet, and those that ask them now.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    queue: Vec<Queued<'a>>,
}

/// A chat in the standing thread's queue, as the page lists it: by the
/// number it is kept by, which the page asks coxd of the chat by, with
/// its project's name, how its report reads, and the entry it asks with
/// when the page can answer it on a card.
#[derive(Serialize)]
struct Queued<'a> {
    kept: ChatId,
    #[serde(skip_serializing_if = "Option::is_none")]
    project: Option<&'a str>,
    report: &'a cox_core::entry::Report,
    #[serde(skip_serializing_if = "Option::is_none")]
    ask: Option<usize>,
}

impl<'a> Queued<'a> {
    fn of(row: &'a QueuedRow) -> Self {
        Self {
            kept: row.kept,
            project: row.project.as_deref(),
            report: &row.report,
            ask: row.ask,
        }
    }
}

impl<'a> Standing<'a> {
    fn of(row: &'a StandingRow) -> Self {
        Self {
            key: row.key,
            kept: row.kept,
            name: &row.name,
            open: row.open,
            again: row.again,
            state: row.state,
            agent: &row.agent,
            pill: row.pill,
            quiet: conversation::QUIET,
            wakes: &row.wakes,
            habits: &row.habits,
            queue: row.queue.iter().map(Queued::of).collect(),
        }
    }
}

/// A project, as the page lists it.
#[derive(Serialize)]
struct Project<'a> {
    id: Option<ProjectId>,
    name: &'a str,
    folder: &'a Path,
    missing: bool,
    archived: bool,
    deleted: bool,
}

impl<'a> Project<'a> {
    fn of(row: &'a ProjectRow) -> Self {
        Self {
            id: row.id,
            name: &row.name,
            folder: &row.folder,
            missing: row.missing,
            archived: row.archived,
            deleted: row.deleted,
        }
    }
}

/// A chat, as the page lists it. A field the page comes to read of a
/// chat's row is added here, and one whose change the page is to hear
/// of, to ask coxd again, as `ending` is for what the human may do of a
/// sketch.
#[derive(Serialize)]
#[expect(
    clippy::struct_excessive_bools,
    reason = "how a chat stands, each apart, as the window's row has them"
)]
struct Chat<'a> {
    key: u64,
    project: usize,
    kept: Option<ChatId>,
    name: &'a str,
    open: bool,
    again: bool,
    state: State,
    unread: bool,
    /// What it needs of the human, which the page counts it by.
    #[serde(skip_serializing_if = "Option::is_none")]
    needs: Option<Needs>,
    #[serde(skip_serializing_if = "Option::is_none")]
    goal: Option<&'a Goal>,
    parent: Option<u64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    setup: Option<Apart<'a>>,
    ending: bool,
    agent: &'a str,
    #[serde(skip_serializing_if = "<[_]>::is_empty")]
    background: &'a [Background],
    #[serde(skip_serializing_if = "<[_]>::is_empty")]
    pulls: &'a [PullRow],
    #[serde(skip_serializing_if = "Option::is_none")]
    resolved: Option<&'a Resolved>,
    #[serde(skip_serializing_if = "Option::is_none")]
    cut_off: Option<&'a TurnEnd>,
}

/// Of how a chat's agent is set up, where it works apart from its
/// project: all the page reads of it.
#[derive(Serialize)]
struct Apart<'a> {
    #[serde(skip_serializing_if = "Option::is_none")]
    folder: Option<&'a Path>,
    #[serde(skip_serializing_if = "Option::is_none")]
    sketch: Option<Sketch>,
}

impl<'a> Chat<'a> {
    /// The chat of `row`, `archived` or not.
    fn of(row: &'a ChatRow, archived: bool) -> Self {
        let setup = row.setup.as_ref().map(|setup| Apart {
            folder: setup.folder.as_deref(),
            sketch: setup.sketch,
        });
        Self {
            key: row.key,
            project: row.project,
            kept: row.kept,
            name: &row.name,
            open: row.open,
            again: row.again,
            state: row.state,
            unread: row.unread,
            needs: Needs::of(&Stands::of(row, archived)),
            goal: row.goal.as_ref(),
            parent: row.parent,
            setup: setup.filter(|apart| apart.folder.is_some() || apart.sketch.is_some()),
            ending: row.ending,
            agent: &row.agent,
            background: &row.background,
            pulls: &row.pulls,
            resolved: row.resolved.as_ref(),
            cut_off: row.cut_off.as_ref(),
        }
    }
}

/// `listing` as a phone's page is told it, as JSON, and its tag, which
/// the JSON gives too, as `"tag"`: the start of the sum of the rest, so
/// that two lists the page would read alike are tagged alike.
pub(super) fn listed(listing: &Listing) -> serde_json::Result<(String, String)> {
    let json = serde_json::to_string(&Listed {
        projects: listing.projects.iter().map(Project::of).collect(),
        chats: listing
            .chats
            .iter()
            .map(|row| Chat::of(row, false))
            .collect(),
        archived: listing
            .archived
            .iter()
            .map(|row| Chat::of(row, true))
            .collect(),
        agents: &listing.agents,
        standing: listing.standing.as_deref().map(Standing::of),
    })?;
    let sum = format!("{:x}", Sha256::digest(&json));
    let tag = sum[..16].to_owned();
    // The list is an object of the fields above, never empty, and a tag
    // is hexadecimal.
    let fields = json.strip_suffix('}').unwrap_or(&json);
    Ok((format!("{fields},\"tag\":\"{tag}\"}}"), tag))
}

#[cfg(test)]
mod tests {
    use std::path::PathBuf;

    use cox_core::store::{Unseen, Wrote};

    use super::*;
    use crate::agent::setup::Setup;
    use crate::chat::spent::Spent;

    fn listing(rows: Vec<ChatRow>) -> Listing {
        Listing {
            projects: vec![ProjectRow {
                id: None,
                name: "Cox".to_owned(),
                folder: PathBuf::from("/home"),
                missing: false,
                archived: false,
                deleted: false,
                about: Some("What the project is.".to_owned()),
                last: Some(7),
            }],
            chats: rows,
            agents: vec![
                AgentRow {
                    id: "claude".to_owned(),
                    name: "Claude".to_owned(),
                    ..AgentRow::default()
                },
                AgentRow {
                    id: "registry:gemini".to_owned(),
                    name: "Gemini CLI".to_owned(),
                    description: Some("Installed: /opt/homebrew/bin/gemini".to_owned()),
                    group: Some("ACP Registry".to_owned()),
                    off: true,
                },
            ],
            chosen: 0,
            ..Listing::default()
        }
    }

    /// A chat an agent opened, handed a long context.
    fn opened_by_an_agent() -> ChatRow {
        let context = "Keep to this for the whole session. ".repeat(40);
        serde_json::from_value(serde_json::json!({
            "key": 7, "project": 0, "kept": 12, "name": "chat 7", "named": "FirstLine",
            "open": true, "again": true, "state": "Idle", "unread": false, "goal": null,
            "parent": 3, "setup": { "context": context }, "ending": false, "agent": "claude",
        }))
        .unwrap()
    }

    #[test]
    fn tells_a_phone_what_its_page_reads_of_a_chat_and_no_more() {
        let (json, tag) = listed(&listing(vec![opened_by_an_agent()])).unwrap();
        let told: serde_json::Value = serde_json::from_str(&json).unwrap();
        assert_eq!(
            told,
            serde_json::json!({
                "projects": [{
                    "id": null, "name": "Cox", "folder": "/home",
                    "missing": false, "archived": false, "deleted": false,
                }],
                "chats": [{
                    "key": 7, "project": 0, "kept": 12, "name": "chat 7",
                    "open": true, "again": true, "state": "Idle", "unread": false,
                    "parent": 3, "ending": false, "agent": "claude",
                }],
                "archived": [],
                "agents": [
                    { "id": "claude", "name": "Claude" },
                    {
                        "id": "registry:gemini", "name": "Gemini CLI",
                        "description": "Installed: /opt/homebrew/bin/gemini",
                        "group": "ACP Registry", "off": true,
                    },
                ],
                "tag": tag,
            })
        );
    }

    #[test]
    fn tells_a_phone_the_standing_thread_s_queue_by_the_numbers_the_chats_are_kept_by() {
        let mut with = listing(vec![opened_by_an_agent()]);
        with.standing = Some(
            serde_json::from_value(serde_json::json!({
                "key": 9, "kept": 30, "name": "Cox", "open": false, "again": true,
                "state": "Closed", "agent": "claude", "cwd": "/home",
                "pill": { "pill": "sleeps" },
            }))
            .unwrap(),
        );
        let (json, tag) = listed(&with).unwrap();
        let told: serde_json::Value = serde_json::from_str(&json).unwrap();
        assert_eq!(
            told["standing"].get("queue"),
            None,
            "none while it is empty"
        );

        // Each chat by the number it is kept by, and not by the key the
        // window names it by.
        let mut queued = with;
        queued.standing.as_mut().unwrap().queue = serde_json::from_value(serde_json::json!([
            {
                "key": 4, "kept": 9, "project": "shop",
                "report": { "name": "Login", "stands": { "asks": "to allow a tool call" } },
                "ask": 7,
            },
            {
                "key": 5, "kept": 12,
                "report": { "name": "Cart total check", "stands": "ended", "said": "Adds up." },
            },
        ]))
        .unwrap();
        let (json, with_a_queue) = listed(&queued).unwrap();
        let told_queued: serde_json::Value = serde_json::from_str(&json).unwrap();
        assert_eq!(
            told_queued["standing"]["queue"],
            serde_json::json!([
                {
                    "kept": 9, "project": "shop",
                    "report": { "name": "Login", "stands": { "asks": "to allow a tool call" } },
                    "ask": 7,
                },
                {
                    "kept": 12,
                    "report": { "name": "Cart total check", "stands": "ended", "said": "Adds up." },
                },
            ])
        );
        assert_ne!(with_a_queue, tag);
    }

    #[test]
    fn tells_a_phone_the_standing_thread_apart_from_the_chats() {
        let mut with = listing(vec![opened_by_an_agent()]);
        let (_, without) = listed(&with).unwrap();
        with.standing = Some(
            serde_json::from_value(serde_json::json!({
                "key": 9, "kept": 30, "name": "Cox", "open": false, "again": true,
                "state": "Closed", "agent": "claude", "cwd": "/home",
                "pill": { "pill": "sleeps", "next": 1_764_579_600_000_i64 },
            }))
            .unwrap(),
        );

        let (json, tag) = listed(&with).unwrap();

        let told: serde_json::Value = serde_json::from_str(&json).unwrap();
        assert_eq!(
            told["standing"],
            serde_json::json!({
                "key": 9, "kept": 30, "name": "Cox", "open": false, "again": true,
                "state": "Closed", "agent": "claude",
                "pill": "sleeps", "next": 1_764_579_600_000_i64,
                "quiet": "NOTHING TO TELL",
            })
        );
        assert_eq!(told["chats"].as_array().unwrap().len(), 1);
        assert_ne!(tag, without, "a page that held the list without it is told");
        // The wakes it booked are told with it, to list and take back.
        let mut booked = with.clone();
        booked.standing.as_mut().unwrap().wakes = vec![BookedWake {
            id: 3,
            at: 1_764_583_200_000,
            why: "look at the review".to_owned(),
            booked: 1_764_579_600_000,
        }];
        let (json, with_a_wake) = listed(&booked).unwrap();
        let told_booked: serde_json::Value = serde_json::from_str(&json).unwrap();
        assert_eq!(
            told_booked["standing"]["wakes"],
            serde_json::json!([{
                "id": 3, "at": 1_764_583_200_000_i64, "why": "look at the review",
                "booked": 1_764_579_600_000_i64,
            }])
        );
        assert_ne!(with_a_wake, tag);
        // The human's habits are told with it, to list, change and remove.
        let mut kept = with.clone();
        kept.standing.as_mut().unwrap().habits = vec![
            Habit {
                id: 1,
                text: "Confirm before a merge.".to_owned(),
                by: Wrote::Human,
                kept: 1_764_579_600_000,
            },
            Habit {
                id: 2,
                text: "報告は日本語で書く。".to_owned(),
                by: Wrote::Thread {
                    said: "報告は必ず日本語で".to_owned(),
                },
                kept: 1_764_579_600_000,
            },
        ];
        let (json, with_habits) = listed(&kept).unwrap();
        let told_kept: serde_json::Value = serde_json::from_str(&json).unwrap();
        assert_eq!(
            told_kept["standing"]["habits"],
            serde_json::json!([
                {
                    "id": 1, "text": "Confirm before a merge.", "by": "Human",
                    "kept": 1_764_579_600_000_i64,
                },
                {
                    "id": 2, "text": "報告は日本語で書く。",
                    "by": { "Thread": { "said": "報告は必ず日本語で" } },
                    "kept": 1_764_579_600_000_i64,
                },
            ])
        );
        assert_ne!(with_habits, tag);
        let mut asks = with.clone();
        asks.standing.as_mut().unwrap().pill = Pill::Asks;
        assert_ne!(listed(&asks).unwrap().1, tag);
        let mut unseen = with;
        unseen.standing.as_mut().unwrap().pill = Pill::Unseen(Unseen {
            found: 2,
            reported: 1,
        });
        let (json, counted) = listed(&unseen).unwrap();
        let told: serde_json::Value = serde_json::from_str(&json).unwrap();
        assert_eq!(
            (&told["standing"]["pill"], &told["standing"]["found"]),
            (&serde_json::json!("unseen"), &serde_json::json!(2))
        );
        assert_eq!(told["standing"]["reported"], 1);
        assert_ne!(counted, tag, "a page is told as what ended unseen changes");
    }

    #[test]
    fn tells_a_phone_where_a_chat_works_apart_from_its_project() {
        let mut row = opened_by_an_agent();
        row.setup = Some(Setup {
            context: Some("Try it.".to_owned()),
            folder: Some(PathBuf::from("/sketches/app")),
            sketch: Some(Sketch::Empty),
            ..Setup::default()
        });
        let (json, _) = listed(&listing(vec![row])).unwrap();
        let told: serde_json::Value = serde_json::from_str(&json).unwrap();
        assert_eq!(
            told["chats"][0]["setup"],
            serde_json::json!({ "folder": "/sketches/app", "sketch": "empty" })
        );
    }

    #[test]
    fn tags_alike_two_lists_a_page_reads_alike() {
        let row = opened_by_an_agent();
        let (_, before) = listed(&listing(vec![row.clone()])).unwrap();

        let mut spent = row.clone();
        spent.spent = Some(Spent::default());
        spent.active = 1_800_000_000_000;
        let (_, after_spending) = listed(&listing(vec![spent])).unwrap();
        assert_eq!(after_spending, before);

        let mut busy = row;
        busy.state = State::Busy;
        let (_, at_work) = listed(&listing(vec![busy])).unwrap();
        assert_ne!(at_work, before);
    }

    #[test]
    fn tells_a_phone_what_a_chat_needs_of_the_human_and_tags_the_list_anew_as_it_changes() {
        let needs = |listing: &Listing| {
            let (json, tag) = listed(listing).unwrap();
            let told: serde_json::Value = serde_json::from_str(&json).unwrap();
            let of = |chats: &str| told[chats].get(0).map(|chat| chat["needs"].clone());
            (of("chats"), of("archived"), tag)
        };
        let row = opened_by_an_agent();
        let (at_rest, _, before) = needs(&listing(vec![row.clone()]));
        assert_eq!(at_rest, Some(serde_json::Value::Null));

        let mut unread = row.clone();
        unread.unread = true;
        let (ended_unseen, _, _) = needs(&listing(vec![unread]));
        assert_eq!(ended_unseen, Some(serde_json::Value::Null));

        let mut cut = row.clone();
        cut.cut_off = Some(TurnEnd {
            at: 7,
            how: cox_core::store::Ended::Limited,
            why: None,
        });
        let (cut_off, _, tag) = needs(&listing(vec![cut.clone()]));
        assert_eq!(cut_off, Some(serde_json::json!("cut_off")));
        assert_ne!(tag, before, "a page is told as what a chat needs changes");
        // The list reads the same but for where the chat is: put away, it
        // needs nothing, unless it asks.
        let mut away = listing(Vec::new());
        away.archived = vec![cut];
        assert_eq!(needs(&away).1, Some(serde_json::Value::Null));
        let mut asks = row;
        asks.state = State::Asking;
        away.archived = vec![asks];
        assert_eq!(needs(&away).1, Some(serde_json::json!("asks")));
    }
}
