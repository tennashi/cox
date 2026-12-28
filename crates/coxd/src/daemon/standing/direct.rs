//! What the human does in a chat directly, not through the standing
//! thread: which message does what ([`directly`]), held on the chat's slot
//! ([`Direct`]), and told to the thread's agent, once, with its next line
//! ([`direct_told`]).

use std::fmt::Write as _;
use std::time::Instant;

use cox_core::entry::{self, Entry};
use jiff::Timestamp;
use jiff::tz::TimeZone;

use super::super::chat::Chat;
use super::super::wire::ToDaemon;
use super::super::{Daemon, Project, Slot, Whose, working};
use super::{Standing, asked, state_of};
use crate::chats::chat::conversation::State;

/// How many chats the human did something in directly the agent is told
/// of with a line, at most, the last first.
pub(super) const DIRECT_TOLD: usize = 8;

/// How much of a line the human wrote in a chat, or of what a chat asked
/// them, the agent is told with what they did, at most, in characters.
pub(super) const WROTE_TOLD: usize = 120;

/// What the human did in the chats directly is told under, with a line.
/// It is in the thread's prompts, as [`super::STANCE`] is, and holds none of the
/// words the window tests' fake agent takes for cues.
pub(in crate::daemon) const DIRECT: &str = "What the human did in the chats themselves, not through \
    you, since a line last told you. They know it: never tell it back to them, and it alone is \
    nothing to report, nor a reason for a wake not to end quietly. Hold what you say of these \
    chats to it, and to how each stands now:";

/// What the human did last in a chat directly, not through the thread,
/// and when. How the chat stands is told beside it as it stands when a
/// line tells it, never as it stood then.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(in crate::daemon) struct Direct {
    pub at: Timestamp,
    pub did: Did,
}

/// What the human did in a chat directly.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(in crate::daemon) enum Did {
    /// Answered what it asked them: the ask of this number in its
    /// conversation (see [`asked`]).
    Answered { ask: usize },
    /// Wrote it a line, which starts as `said`.
    Wrote { said: String },
    /// Stopped its turn.
    Stopped,
    /// Marked it done.
    Resolved,
    /// Reopened it, marked done.
    Reopened,
    /// Archived it.
    Archived,
    /// Brought it back from the archive.
    BroughtBack,
}

/// What `message`, from the window or a phone, has the human do in a chat
/// directly, and in which, by its key: nothing unless it is done to one
/// chat, which is not the thread's, going by `thread` if there is one,
/// and changes how the chat stands before it is done, as `chat` answers
/// its slot and whether it is archived. A choice where nothing is asked,
/// an empty line, stopping a chat that is not at work, and marking done
/// one that is are none. Each message is named, as in [`super::takes`], so that
/// a new one is put on one side before Cox builds.
pub(in crate::daemon) fn directly<'a>(
    message: &ToDaemon,
    thread: Option<u64>,
    chat: impl Fn(u64) -> Option<(&'a Slot, bool)>,
) -> Option<(u64, Did)> {
    let of = |key: u64| chat(key).filter(|_| Some(key) != thread);
    let did = match message {
        ToDaemon::Choose { key, .. } | ToDaemon::AnswerQuestion { key, .. } => {
            let (slot, _) = of(*key)?;
            let (ask, _) = slot.chat.as_ref()?.conversation().asks_now()?;
            (*key, Did::Answered { ask })
        }
        ToDaemon::Submit {
            key,
            text,
            attached,
            ..
        } => {
            of(*key)?;
            if !entry::says_something(text, attached) {
                return None;
            }
            let said = starts(text, WROTE_TOLD);
            (*key, Did::Wrote { said })
        }
        ToDaemon::Stop { key } => {
            let (slot, _) = of(*key)?;
            if !working(state_of(slot)) {
                return None;
            }
            (*key, Did::Stopped)
        }
        ToDaemon::Resolve { key, resolved } => {
            let (slot, _) = of(*key)?;
            match (slot.resolved.is_some(), *resolved) {
                (false, true) => (*key, Did::Resolved),
                (true, false) => (*key, Did::Reopened),
                _ => return None,
            }
        }
        ToDaemon::Archive { key, archived } => match (of(*key)?.1, *archived) {
            (false, true) => (*key, Did::Archived),
            (true, false) => (*key, Did::BroughtBack),
            _ => return None,
        },
        // What changes nothing of how a chat's work stands.
        ToDaemon::Shown { .. }
        | ToDaemon::Watch { .. }
        | ToDaemon::TakeBack { .. }
        | ToDaemon::Rename { .. }
        | ToDaemon::Set { .. }
        | ToDaemon::SwitchAgent { .. }
        | ToDaemon::AnswerProposal { .. }
        | ToDaemon::AnswerKeep { .. }
        | ToDaemon::SaveToWiki { .. }
        // What is done to the thread alone, or to no chat.
        | ToDaemon::Float { .. }
        | ToDaemon::Over { .. }
        | ToDaemon::Unbook { .. }
        | ToDaemon::Habit(_)
        | ToDaemon::Pulse { .. }
        | ToDaemon::Open { .. }
        | ToDaemon::NewProject(_)
        | ToDaemon::NewProjectAside
        | ToDaemon::NewChat { .. }
        | ToDaemon::StageOf { .. }
        | ToDaemon::Tabs { .. }
        | ToDaemon::Ran { .. }
        | ToDaemon::Seen { .. }
        | ToDaemon::Looked { .. }
        | ToDaemon::Prepared { .. }
        | ToDaemon::Home { .. }
        | ToDaemon::UnpairPhones
        | ToDaemon::PhoneChanged
        | ToDaemon::Mcp(_)
        | ToDaemon::RenameProject { .. }
        | ToDaemon::SetAbout { .. }
        | ToDaemon::KeepAel { .. }
        | ToDaemon::CompareWith { .. }
        | ToDaemon::ArchiveProject { .. }
        | ToDaemon::DeleteProject { .. }
        | ToDaemon::Sync { .. }
        | ToDaemon::Map { .. } => return None,
    };
    Some(did)
}

/// How `text` starts, on one line, cut at `most` characters.
fn starts(text: &str, most: usize) -> String {
    let text = text.split_whitespace().collect::<Vec<_>>().join(" ");
    match text.char_indices().nth(most) {
        Some((cut, _)) => format!("{}\u{2026}", text[..cut].trim_end()),
        None => text,
    }
}

/// What the human did, `did`, in the chat of `slot`, after "the human",
/// as the thread's agent is told it: an answer with what was asked and
/// what they answered, when Cox holds the ask.
fn did_told(slot: &Slot, did: &Did) -> String {
    match did {
        Did::Answered { ask } => {
            let asked = slot
                .chat
                .as_ref()
                .and_then(|chat| chat.conversation().entries().get(*ask));
            match asked {
                Some(Entry::Permission {
                    title,
                    options,
                    chosen: Some(chosen),
                    ..
                }) => format!(
                    "answered what it asked, to allow a tool call (ask {ask}), \"{}\", with \
                     \"{}\"",
                    starts(title, WROTE_TOLD),
                    options.get(*chosen).map_or("", String::as_str)
                ),
                Some(Entry::Question {
                    message,
                    questions,
                    answer: Some(answer),
                    ..
                }) => format!(
                    "answered what it asked (ask {ask}), \"{}\", with: {}",
                    starts(message, WROTE_TOLD),
                    answer.said(questions)
                ),
                Some(Entry::Login {
                    chosen: Some(_), ..
                }) => format!("chose a way to log in, as it asked (ask {ask})"),
                _ => format!("answered what it asked (ask {ask})"),
            }
        }
        Did::Wrote { said } if said.is_empty() => "wrote it a line".to_owned(),
        Did::Wrote { said } => format!("wrote it a line, which starts: \"{said}\""),
        Did::Stopped => "stopped it".to_owned(),
        Did::Resolved => "marked it done".to_owned(),
        Did::Reopened => "reopened it".to_owned(),
        Did::Archived => "archived it".to_owned(),
        Did::BroughtBack => "brought it back from the archive".to_owned(),
    }
}

/// How the chat of `slot`, `archived` or not, stands at `now`, as the
/// thread's agent is told it beside what the human did in it: archived,
/// marked done, and that it asks the human, with all of what it asks
/// (see [`asked::told`]), or is at work; or else that its turn ended,
/// or, of one that took none yet, that it is not at work.
fn stands_told(slot: &Slot, archived: bool, now: Instant) -> String {
    let mut stands: Vec<String> = Vec::new();
    if archived {
        stands.push("archived".to_owned());
    }
    if slot.resolved.is_some() {
        stands.push("marked done".to_owned());
    }
    let conversation = slot.chat.as_ref().map(Chat::conversation);
    let state = state_of(slot);
    if state == State::Asking {
        stands.push(
            match conversation.and_then(|conversation| conversation.asks_now()) {
                Some((at, entry)) => asked::told(at, entry).replace('\n', "\n  "),
                // A chat that works on another machine: Cox holds only what
                // it asks in short.
                None => format!(
                    "asks the human: {}",
                    conversation
                        .and_then(|conversation| conversation.asking_for())
                        .unwrap_or("something")
                ),
            },
        );
    } else if working(state) || slot.at_work(now) {
        stands.push("at work".to_owned());
    } else if stands.is_empty() {
        let took_a_turn =
            conversation.is_some_and(|conversation| conversation.turn_opener().is_some());
        stands.push(
            if took_a_turn {
                "its turn ended"
            } else {
                "not at work"
            }
            .to_owned(),
        );
    }
    stands.join(", ")
}

/// What the thread's agent, whose chat goes by the key `thread`, is told
/// of what the human did in the chats directly since `heard` (see
/// [`directly`]), in the time of `zone`, and when the last of it was, for
/// [`Standing::told`] to keep once the line went; or nothing, when they
/// did nothing since. Of the chats listed, `chats`, and those put away,
/// `archived`, each of `projects`: the last first, [`DIRECT_TOLD`] at
/// most, each by its title, its number and its project, with when, what
/// they did, and how it stands at `now`; and, of a chat the thread
/// opened that became the human's, that it reports to the thread no
/// more.
pub(in crate::daemon) fn direct_told(
    projects: &[Project],
    chats: &[Slot],
    archived: &[Slot],
    thread: u64,
    heard: Timestamp,
    zone: &TimeZone,
    now: Instant,
) -> Option<(String, Timestamp)> {
    let mut did: Vec<(&Slot, bool, &Direct)> = chats
        .iter()
        .map(|slot| (slot, false))
        .chain(archived.iter().map(|slot| (slot, true)))
        .filter(|(slot, _)| slot.key != thread)
        .filter_map(|(slot, archived)| {
            let direct = slot.direct.as_ref()?;
            (direct.at > heard).then_some((slot, archived, direct))
        })
        .collect();
    did.sort_by_key(|(_, _, direct)| std::cmp::Reverse(direct.at));
    let to = did.first()?.2.at;
    let mut told = DIRECT.to_owned();
    for (slot, archived, direct) in did.iter().take(DIRECT_TOLD) {
        let _ = write!(told, "\n- \"{}\"", slot.name);
        if let Some(kept) = slot.kept {
            let _ = write!(told, " (chat {})", kept.number());
        }
        match projects
            .get(slot.project)
            .filter(|project| project.id.is_some())
        {
            Some(project) => {
                let _ = write!(told, ", in {}", project.name);
            }
            None => told.push_str(", in no project"),
        }
        let _ = write!(
            told,
            ", at {}: the human {}.",
            direct.at.to_zoned(zone.clone()).strftime("%H:%M"),
            did_told(slot, &direct.did)
        );
        if slot.parent == Some(thread) && slot.whose == Whose::Human {
            told.push_str(" It is theirs now, and reports to you no more.");
        }
        let _ = write!(
            told,
            " It stands now: {}",
            stands_told(slot, *archived, now)
        );
    }
    if did.len() > DIRECT_TOLD {
        let _ = write!(told, "\n- and {} more", did.len() - DIRECT_TOLD);
    }
    Some((told, to))
}

impl Daemon {
    /// What `message` has the human do in a chat directly, not through
    /// the standing thread, as the chat stands before it is done (see
    /// [`directly`]).
    pub(in crate::daemon) fn directly(&self, message: &ToDaemon) -> Option<(u64, Did)> {
        let thread = self.standing.as_ref().map(Standing::key);
        directly(message, thread, |key| {
            let listed = self.chats.iter().map(|slot| (slot, false));
            let archived = self.archived.iter().map(|slot| (slot, true));
            listed.chain(archived).find(|(slot, _)| slot.key == key)
        })
    }

    /// The human did `did` in a chat directly, now: it is held on the
    /// chat's slot for the standing thread's next line, and what was
    /// gathered of the chat to wake the thread on is settled by it.
    pub(in crate::daemon) fn did(&mut self, did: Option<(u64, Did)>) {
        let Some((key, did)) = did else {
            return;
        };
        self.gathered.forget(key);
        if let Some(slot) = self.slot_mut(key) {
            slot.direct = Some(Direct {
                at: jiff::Timestamp::now(),
                did,
            });
        }
    }

    /// What the standing thread's agent, whose chat goes by `key`, is told
    /// of what the human did in the chats directly since a line last told
    /// it, in the time of `zone`, and when the last of it was (see
    /// [`direct_told`]).
    pub(super) fn standing_direct(
        &self,
        key: u64,
        zone: &jiff::tz::TimeZone,
    ) -> Option<(String, jiff::Timestamp)> {
        direct_told(
            &self.projects,
            &self.chats,
            &self.archived,
            key,
            self.standing.as_ref()?.heard(),
            zone,
            Instant::now(),
        )
    }
}
