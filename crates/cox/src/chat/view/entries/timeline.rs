//! The timeline of the conversation: what shows in each of its places, in
//! order, and who the timeline names beside it.

use std::ops::Range;

use cox_core::theme::{ASKING, BORDER, FAINT, FOREGROUND, SURFACE, chat_color};
use coxd::chats::chat::conversation::{self, Entry, State};
use gpui::{AnyElement, SharedString, div, prelude::*, px, rgb};

use super::label;
use super::plan::drift_revision;
use crate::chat::view::ChatView;

/// What the conversation shows in one place: one entry, or the work of
/// the entries in a range, which the agent did one after another.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) enum Shown {
    Entry(usize),
    Work(Range<usize>),
    /// The turns of wakes of the standing thread, one after another, that
    /// found nothing for the human: one row, until they open it.
    Quiet(Range<usize>),
    /// What the human closes the work on, after the entries, which
    /// number this many (see [`super::closing::closing`]).
    Closing(usize),
}

/// Who says an entry, as the timeline of the conversation names them.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Speaker {
    Human,
    /// Cox, in the human's place.
    Cox,
    Agent,
}

impl Speaker {
    /// Who says `entry`: none for Cox's notes, which go with whoever
    /// spoke last.
    fn of(entry: &Entry) -> Option<Self> {
        match entry {
            Entry::Human(_) | Entry::Attached(_) | Entry::OnStep(_) => Some(Self::Human),
            Entry::Cox(_)
            | Entry::Wake(_)
            | Entry::Reports(_)
            | Entry::Keep { .. }
            | Entry::Checks(_)
            | Entry::Event { .. } => Some(Self::Cox),
            Entry::Note(_) | Entry::Compacted(_) | Entry::Aside(_) | Entry::Switched { .. } => None,
            _ => Some(Self::Agent),
        }
    }
}

/// What the timeline marks beside an entry: a speaker, by name, where
/// they start, in their color, or, where the entry names them itself, by
/// the dot alone, or what asks the human.
#[derive(Clone, Debug)]
pub(super) enum Mark {
    Named(SharedString, u32),
    Starts(u32),
    Asking,
}

/// One place of the conversation: what shows there, what the timeline
/// marks beside it, and, for the work of an agent where it starts with
/// it, the agent's name, on the work's own line.
#[derive(Clone, Debug)]
pub(in crate::chat::view) struct Place {
    pub(super) shown: Shown,
    pub(super) mark: Option<Mark>,
    pub(super) name: Option<SharedString>,
}

impl Place {
    /// The first entry the place shows, which stays the same as the
    /// place grows, as work does with each step.
    pub(in crate::chat::view) fn first(&self) -> usize {
        match &self.shown {
            Shown::Entry(index) | Shown::Closing(index) => *index,
            Shown::Work(work) | Shown::Quiet(work) => work.start,
        }
    }

    /// The turns of the wakes that found nothing it shows, if it is a
    /// run of them.
    pub(in crate::chat::view) fn quiet(&self) -> Option<Range<usize>> {
        match &self.shown {
            Shown::Quiet(run) => Some(run.clone()),
            _ => None,
        }
    }
}

/// The name of the agent, along the conversation: the agent the chat
/// talked to first, until it switched to another.
struct AgentNames {
    now: String,
}

impl AgentNames {
    /// The names along `entries`, of which the agent the chat talks to now
    /// is `current`.
    fn new(entries: &[Entry], current: String) -> Self {
        let first = entries.iter().find_map(|entry| match entry {
            Entry::Switched { from, .. } => Some(from.clone()),
            _ => None,
        });
        Self {
            now: first.unwrap_or(current),
        }
    }

    fn switch(&mut self, to: &str) {
        to.clone_into(&mut self.now);
    }

    fn now(&self) -> &str {
        &self.now
    }
}

/// How far right of the timeline's line what is on it starts, and where
/// the line runs.
const TIMELINE_INDENT: f32 = 28.;
const LINE_LEFT: f32 = 9.;

/// `element` on the timeline down the conversation's left: the line,
/// from the first dot down, and the dot and name of `mark`, if it has one.
pub(super) fn on_timeline(first: bool, mark: Option<Mark>, element: AnyElement) -> AnyElement {
    let starts = matches!(mark, Some(Mark::Named(..) | Mark::Starts(_)));
    let (dot, name) = match mark {
        Some(Mark::Named(name, color)) => (Some(color), Some(name)),
        Some(Mark::Starts(color)) => (Some(color), None),
        Some(Mark::Asking) => (Some(ASKING), None),
        None => (None, None),
    };
    div()
        .relative()
        .pl(px(TIMELINE_INDENT))
        .pb(px(10.))
        .when(starts && !first, |row| row.pt(px(8.)))
        .child(
            div()
                .absolute()
                .left(px(LINE_LEFT))
                .top(px(if first { 10. } else { 0. }))
                .bottom_0()
                .w(px(2.))
                .bg(rgb(BORDER)),
        )
        .children(dot.map(|color| {
            div()
                .absolute()
                .left(px(LINE_LEFT - 5.))
                .top(px(if starts && !first { 12. } else { 4. }))
                .size(px(12.))
                .rounded_full()
                .bg(rgb(color))
                .border_3()
                .border_color(rgb(SURFACE))
        }))
        .children(name.map(|name| label().child(name)))
        .child(element)
        .into_any_element()
}

/// Whether `entry` is work the agent does on its way to a reply.
fn is_work(entry: &Entry) -> bool {
    matches!(
        entry,
        Entry::ToolCall { .. } | Entry::Thought(_) | Entry::Plan(_)
    )
}

/// What the conversation shows of `entries`, in order: two entries of
/// work or more in a row fold into one place, and so does a tool call
/// alone, to show as a step. A receipt of how the plan changed that the
/// drift after it tells (see [`drift_revision`]) shows in none. The
/// wakes that found nothing, as coxd tells them (see
/// [`conversation::quiet_runs`]), fold into one place for each run of
/// them, the last turn being none of them while it is `running`.
pub(super) fn shown(entries: &[Entry], running: bool) -> Vec<Shown> {
    let mut quiet = conversation::quiet_runs(entries, running)
        .into_iter()
        .peekable();
    let mut shown = Vec::new();
    let mut index = 0;
    while index < entries.len() {
        if let Some(run) = quiet.next_if(|run| run.start == index) {
            index = run.end;
            shown.push(Shown::Quiet(run));
            continue;
        }
        if drift_revision(entries, index + 1).is_some() {
            index += 1;
            continue;
        }
        let work = entries[index..]
            .iter()
            .take_while(|entry| is_work(entry))
            .count();
        if work > 1 || matches!(entries[index], Entry::ToolCall { .. }) {
            shown.push(Shown::Work(index..index + work));
            index += work;
        } else {
            shown.push(Shown::Entry(index));
            index += 1;
        }
    }
    shown
}

impl ChatView {
    /// The places of the conversation, in order: what each shows, and
    /// what the timeline marks beside it. Working them out reads the
    /// entries alone, so it is cheap; drawing them is not, and the list
    /// draws only the places in sight (see [`Self::render_on_line`]).
    pub(in crate::chat::view) fn places_on_line(&self) -> Vec<Place> {
        let entries = self.conversation.entries();
        let mut agents = AgentNames::new(entries, self.agent_name());
        let mut speaking = None;
        let mut places = Vec::new();
        let running = !matches!(self.conversation.state(), State::Idle | State::Closed);
        for shown in shown(entries, running) {
            let first = match &shown {
                Shown::Entry(index) | Shown::Closing(index) => *index,
                Shown::Work(work) => work.start,
                // A row across the conversation, of no speaker, after
                // which whoever speaks is named again.
                Shown::Quiet(_) => {
                    speaking = None;
                    places.push(Place {
                        shown,
                        mark: None,
                        name: None,
                    });
                    continue;
                }
            };
            let entry = &entries[first];
            if let Entry::Switched { to, .. } = entry {
                agents.switch(to);
            }
            let speaker = Speaker::of(entry);
            // A speaker is named where they start, and what asks the
            // human is marked wherever it is.
            let asking = matches!(entry, Entry::Permission { .. } | Entry::Question { .. })
                && self.conversation.asked_at() == Some(first);
            let starts = speaker.is_some() && speaker != speaking;
            if speaker.is_some() {
                speaking = speaker;
            }
            let mut mark = if asking {
                Some(Mark::Asking)
            } else if starts {
                speaker.map(|speaker| match speaker {
                    Speaker::Human => Mark::Named("YOU".into(), FOREGROUND),
                    Speaker::Cox => Mark::Named("COX".into(), FAINT),
                    Speaker::Agent => {
                        Mark::Named(agents.now().to_uppercase().into(), chat_color(self.key))
                    }
                })
            } else {
                None
            };
            // The work names who did it on its own line, ahead of its
            // steps.
            let name = match (&shown, mark.take()) {
                (Shown::Work(_), Some(Mark::Named(name, color))) => {
                    mark = Some(Mark::Starts(color));
                    Some(name)
                }
                (_, other) => {
                    mark = other;
                    None
                }
            };
            places.push(Place { shown, mark, name });
        }
        if self.closes() {
            places.push(Place {
                shown: Shown::Closing(entries.len()),
                mark: None,
                name: None,
            });
        }
        places
    }
}
