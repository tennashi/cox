//! What is held while the human talks with the standing thread: the chats
//! whose word waits ([`held`]), the queue that lists them to the window and
//! the phones ([`queue`]), how the thread's agent is told them by name
//! ([`held_told`]), and reads them whole with `held_reports`
//! ([`Daemon::held_reports`]).

use std::collections::HashSet;
use std::fmt::Write as _;

use cox_core::entry::{self, Entry};
use jiff::tz::TimeZone;

use super::super::chat::Chat;
use super::super::{Behind, Daemon, Project, Report, Slot, Whose, wire};
use super::gathered::{Gathered, SAID_TOLD, What, happened_told};
use super::{state_of, told_as};
use crate::chats::chat::conversation::State;
use crate::chats::workflow;

/// What the chats whose word is held behind the human's talk with the
/// thread are told under, with a line of the human's. It is in the
/// thread's prompts, as [`super::STANCE`] is, and holds none of the words the
/// window tests' fake agent takes for cues.
pub(in crate::daemon) const HELD: &str = "Held behind this talk: what other chats came to while the human \
    talks with you. Cox holds it in a queue the human can open beside this conversation, and \
    starts no turn of yours on it until the talk has rested a few minutes. Go on with what the \
    human says, and do not bring these up yourself. When they ask what came in, or what is \
    held, name these chats. Before you say what one came to, read it with held_reports, by \
    the chat's number: that answers all of it and takes it from the queue as told, so tell the \
    human what you read. What a chat asks the human is in the projects, whole, by the number \
    answer_chat takes: put its choices to them when they ask, and pass their answer on with \
    answer_chat. A chat that asks stays in the queue until it is answered.";

/// Why a chat's word for the thread is held.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(in crate::daemon) enum Holds {
    /// The thread opened it, and has not heard what it came to: its
    /// report is pending (see [`Daemon::tell_reports`]).
    Report,
    /// The thread did not open it: what happened in it was gathered, and
    /// holds still, as a wake would tell it, `told` (see
    /// [`happened_told`]).
    Happened { what: What, told: String },
}

/// A chat whose word for the thread is held until the human's talk with
/// it has settled: its slot, its project's name, if it is of one, and why.
pub(in crate::daemon) struct Held<'a> {
    pub slot: &'a Slot,
    pub project: Option<&'a str>,
    pub holds: Holds,
    /// When what is held happened, in milliseconds since the epoch.
    at: i64,
}

impl Held<'_> {
    /// Whether what is held is that the chat asks the human something. A
    /// chat that works on another machine asks as its slot says: its
    /// conversation here is a copy, which never does.
    fn asks(&self) -> bool {
        match &self.holds {
            Holds::Report => {
                state_of(self.slot) == State::Asking || self.slot.state == State::Asking
            }
            Holds::Happened { what, .. } => matches!(what, What::Asks { .. }),
        }
    }

    /// The chat as the thread's agent is told it is held: by its title,
    /// its number and its project, with that its turn ended or that it
    /// asks the human, and no more of what it came to.
    fn named(&self) -> String {
        let mut told = format!("- \"{}\"", self.slot.name);
        if let Some(kept) = self.slot.kept {
            let _ = write!(told, " (chat {})", kept.number());
        }
        match self.project {
            Some(project) => {
                let _ = write!(told, ", in {project}");
            }
            None => told.push_str(", in no project"),
        }
        told.push_str(if self.asks() {
            ": asks the human."
        } else {
            ": its turn ended."
        });
        told
    }
}

/// The chats whose word for the thread, which goes by the key `thread`,
/// is held, in the order it happened: read from where each is held, the
/// chats listed, `chats`, and put away, `archived`, each of `projects`,
/// and what was `gathered`, in the time of `zone`. Those the thread
/// opened whose report it has not heard, and those it did not open of
/// which what was gathered holds still (see [`happened_told`]).
pub(in crate::daemon) fn held<'a>(
    projects: &'a [Project],
    chats: &'a [Slot],
    archived: &'a [Slot],
    gathered: &Gathered,
    thread: u64,
    zone: &TimeZone,
) -> Vec<Held<'a>> {
    let project = |slot: &Slot| {
        projects
            .get(slot.project)
            .filter(|project| project.id.is_some())
            .map(|project| project.name.as_str())
    };
    let reports = chats.iter().chain(archived).filter_map(|slot| {
        let pending = matches!(
            slot.whose,
            Whose::Agent { parent, report: Report::Pending } if parent == thread
        );
        pending.then(|| Held {
            slot,
            project: project(slot),
            holds: Holds::Report,
            at: slot.active,
        })
    });
    let happened = gathered.happened().iter().filter_map(|happened| {
        let slot = chats
            .iter()
            .chain(archived)
            .find(|slot| slot.key == happened.chat)?;
        let told = happened_told(slot, project(slot), happened, zone)?;
        Some(Held {
            slot,
            project: project(slot),
            holds: Holds::Happened {
                what: happened.what,
                told,
            },
            at: happened.at.as_millisecond(),
        })
    });
    let mut held: Vec<Held<'a>> = reports.chain(happened).collect();
    held.sort_by_key(|held| held.at);
    held
}

/// The thread's queue, as the window and the phones list it, for the
/// thread that goes by the key `thread`: a row for each chat whose word
/// is held (see [`held`]), and for every other chat that asks the human
/// now, the thread's own asking left out, whether the thread was told of
/// it or not, until it is answered. Read each time from the chats listed,
/// `chats`, and put away, `archived`, each of `projects`, and from what
/// was `gathered`, in the time of `zone`, and never kept, each standing
/// as `stands` reads it (see [`Daemon::slot_stands`]). The chats
/// that ask come first, in the order the turns they ask in started,
/// which holds for as long as they ask, so that no row moves under the
/// human's hand as the thread is told of it; then each in the order it
/// happened.
pub(in crate::daemon) fn queue(
    projects: &[Project],
    chats: &[Slot],
    archived: &[Slot],
    gathered: &Gathered,
    thread: u64,
    zone: &TimeZone,
    stands: impl Fn(&Slot) -> Option<crate::agent::mcp::Waited>,
) -> Vec<wire::Queued> {
    let held = held(projects, chats, archived, gathered, thread, zone);
    let asking = chats
        .iter()
        .chain(archived)
        .filter(|slot| slot.asks && slot.key != thread)
        .filter(|slot| !held.iter().any(|held| held.slot.key == slot.key));
    let mut rows: Vec<(&Slot, Option<&str>, i64)> = held
        .iter()
        .map(|held| (held.slot, held.project, held.at))
        .chain(asking.map(|slot| {
            let project = projects
                .get(slot.project)
                .filter(|project| project.id.is_some())
                .map(|project| project.name.as_str());
            (slot, project, slot.active)
        }))
        .collect();
    rows.sort_by_key(|(slot, _, at)| (!slot.asks, if slot.asks { slot.active } else { *at }));
    rows.into_iter()
        .filter_map(|(slot, project, _)| queued(slot, project, stands(slot)))
        .collect()
}

/// The row of the thread's queue for the chat of `slot`, of the project
/// named `project`, if it is of one, which stands as `stands`, once
/// read: how a report of it reads (see
/// [`crate::chats::workflow::subagent_reported`]), what it said cut at
/// [`SAID_TOLD`], and the entry it asks with, when that is a card the
/// human answers. None for a chat that is not kept.
fn queued(
    slot: &Slot,
    project: Option<&str>,
    stands: Option<crate::agent::mcp::Waited>,
) -> Option<wire::Queued> {
    let conversation = slot.chat.as_ref().map(Chat::conversation);
    let mut report = match stands {
        Some(stands) => crate::chats::workflow::subagent_reported(&slot.name, &stands),
        // A chat not read since coxd started: Cox holds nothing it said.
        None => entry::Report {
            name: slot.name.clone(),
            stands: entry::Stands::Ended,
            said: None,
            ci: Vec::new(),
        },
    };
    // Its slot says that it asks where Cox holds no word of what: a chat
    // not read, and one on another machine whose coxd told none.
    if slot.asks && !matches!(report.stands, entry::Stands::Asks(_)) {
        report.stands = entry::Stands::Asks("something".to_owned());
    }
    report.said = report.said.map(|said| {
        let said = said.trim();
        match said.char_indices().nth(SAID_TOLD) {
            Some((cut, _)) => format!("{}\u{2026}", said[..cut].trim_end()),
            None => said.to_owned(),
        }
    });
    let ask = conversation
        .filter(|_| slot.asks)
        .and_then(|conversation| conversation.asks_now())
        .filter(|(_, entry)| matches!(entry, Entry::Permission { .. } | Entry::Question { .. }))
        .map(|(ask, _)| ask);
    Some(wire::Queued {
        key: slot.key,
        kept: slot.kept?,
        project: project.map(str::to_owned),
        report,
        ask,
    })
}

/// What the thread's agent is told of the chats `held`, with a line of
/// the human's ([`HELD`], then each by name), and what marks them, each
/// as it happened, and by the entry it asks with, so that a chat that
/// comes to something again, or asks again, is told again; or nothing,
/// when none is held.
pub(in crate::daemon) fn held_told(held: &[Held<'_>]) -> Option<(String, u64)> {
    if held.is_empty() {
        return None;
    }
    let mut told = HELD.to_owned();
    let mut marked = String::new();
    for held in held {
        told.push('\n');
        told.push_str(&held.named());
        let ask = held
            .slot
            .chat
            .as_ref()
            .and_then(|chat| chat.conversation().asks_now())
            .map(|(ask, _)| ask);
        let _ = write!(
            marked,
            "{}:{}:{}:{ask:?};",
            held.slot.key,
            held.at,
            held.asks()
        );
    }
    Some((told, told_as(&marked)))
}

impl Daemon {
    /// The chats whose word for the standing thread is held until the
    /// human's talk with it has settled, in the time of `zone` (see
    /// [`held`]): none while there is no thread.
    pub(super) fn standing_held(&self, zone: &jiff::tz::TimeZone) -> Vec<Held<'_>> {
        let Some(standing) = &self.standing else {
            return Vec::new();
        };
        held(
            &self.projects,
            &self.chats,
            &self.archived,
            &self.gathered,
            standing.key(),
            zone,
        )
    }

    /// Answers the agent of the standing thread, whose chat goes by
    /// `key`, what Cox holds of the chats kept as `chats`, or of every
    /// chat held, as it asks with `held_reports`: of each all that a
    /// report's line or a wake would have told of it, which is told by
    /// that, so that neither tells it again: a chat the thread opened
    /// heard (see [`Self::heard`]), another forgotten of what was
    /// gathered. Then the chats held still, which its agent knows from
    /// there. Only the thread is held anything.
    pub(in crate::daemon) fn held_reports(
        &mut self,
        key: u64,
        chats: Option<&[i64]>,
    ) -> Result<String, String> {
        if !self.standing_is(key) {
            return Err("only the human's standing thread is held reports".to_owned());
        }
        let zone = jiff::tz::TimeZone::system();
        let held: Vec<(i64, u64, Option<String>)> = self
            .standing_held(&zone)
            .iter()
            .filter_map(|held| {
                let told = match &held.holds {
                    Holds::Report => None,
                    Holds::Happened { told, .. } => Some(told.clone()),
                };
                Some((held.slot.kept?.number(), held.slot.key, told))
            })
            .collect();
        let mut asked: Vec<i64> = match chats {
            Some(chats) => chats.to_vec(),
            None => held.iter().map(|(number, ..)| *number).collect(),
        };
        let mut seen = HashSet::new();
        asked.retain(|number| seen.insert(*number));
        let mut told: Vec<String> = Vec::new();
        for number in asked {
            let report = match held.iter().find(|(held, ..)| *held == number) {
                Some((_, chat, Some(happened))) => {
                    self.gathered.forget(*chat);
                    Some(happened.clone())
                }
                Some((_, child, None)) => self.report_of(*child, number).inspect(|_| {
                    self.heard(*child);
                }),
                None => None,
            };
            told.push(report.unwrap_or_else(|| {
                format!(
                    "Chat {number} is not held: Cox holds nothing of it that you were not told. \
                     Read what it talked through with read_chat."
                )
            }));
        }
        let rest = held_told(&self.standing_held(&zone));
        told.push(match &rest {
            Some((rest, _)) => {
                let names = rest.strip_prefix(HELD).unwrap_or(rest);
                format!("Held still:{names}")
            }
            None => "Nothing is held now.".to_owned(),
        });
        if let Some(standing) = &mut self.standing {
            standing.knows_held(rest.map(|(_, mark)| mark));
        }
        Ok(told.join("\n\n"))
    }

    /// The report of the chat `child`, kept as `number`, as the agent
    /// that opened it is told it in a line of reports (see
    /// [`workflow::subagent_report`]), if the chat is there.
    fn report_of(&mut self, child: u64, number: i64) -> Option<String> {
        let slot = self.slot(child)?;
        let (name, ended) = (slot.name.clone(), slot.behind == Behind::Ended);
        let stands = self.stands(child)?;
        Some(workflow::subagent_report(number, &name, &stands, ended))
    }
}
