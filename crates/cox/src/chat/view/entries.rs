//! The entries of a chat's conversation, as the window draws them: what
//! the human sent, and Cox in their place, the agent's replies as
//! Markdown, and its tool calls,
//! permission requests, thoughts and plan, each on a line of its own under
//! a mark of how it stands. What a line stands for, such as a command's
//! output, a change to a file line by line, all the agent thought, or the
//! steps of its plan, opens under it with a click, and shows at first only
//! where the human has something to read: the change a request asks to
//! make, the output of a call that failed, or what the agent is thinking
//! as it thinks it. The work the agent did between its replies, its tool
//! calls, thoughts and plan one after another, folds under a line that
//! counts its steps, the tool calls, each of which shows as a chip of how
//! it went, which opens its line with a click, with the last thought
//! under them, until the human opens the whole of it.

use crate::ui::depth::{self, Stand as _};
use coxd::theme::{CONTROL, PRIMARY_EDGE};
use gpui::rgba;
use std::collections::HashSet;
use std::ops::Range;

use cox_core::diff::Line;
use gpui::{AnyElement, Context, FontWeight, SharedString, Stateful, div, prelude::*, px, rgb};

use cox_core::entry::{MediaKind, Revision, StepsDone};
use cox_core::goal::Goal;

use crate::chat::view::{ChatView, Look};
use crate::stage::commands;
use crate::ui::ellipsis::ellipsis;
use crate::ui::text::Writer;
use crate::vim::hints::Hinted as _;
use coxd::chat::conversation::{
    self, Answer, Attachment, Check, CheckState, Content, Entry, LoginOption, Picked, Proposal,
    Proposed, Question, QuestionAnswer, Report, Stands, State, Step, StepState, ToolCallResult,
};
use coxd::theme::{
    ACCENT, ACCENT_GROUND, ADDED_GROUND, ASKING, ASKING_BUTTON, ASKING_EDGE, ASKING_GROUND, BORDER,
    BORDER_STRONG, BUTTON, BUTTON_HOVER, CODE_FONT, DIM, DISABLED, FAILED, FAILED_GROUND,
    FAILED_MARK, FAINT, FOREGROUND, GROUND, HOVER, LINK, OFFERING_BUTTON, OFFERING_EDGE,
    OFFERING_GROUND, RAISED, REMOVED_GROUND, SURFACE, UI_FONT, chat_color,
};

/// How tall a picture shown in the conversation grows.
const MEDIA_HEIGHT: f32 = 360.;
/// The widest a picture in the conversation is drawn, the panel narrowing it
/// further.
const MEDIA_WIDTH: f32 = 480.;

/// How tall what a tool call shows grows before it scrolls on its own.
const CONTENT_HEIGHT: f32 = 320.;

/// How far the work of a fold, and the steps of a plan, are moved right,
/// under their line.
const INDENT: f32 = 16.;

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
    /// number this many (see [`closing`]).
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

/// What happened, as the line of what ran on it names it: the event, as
/// a trigger's `on` names it.
fn event_label(on: &str) -> &'static str {
    match on {
        "goal.met" => "GOAL MET",
        "wiki.written" => "WIKI WRITTEN",
        "sketch.end" => "SKETCH ENDED",
        "chat.open" => "CHAT OPENED",
        "plan.changed" => "PLAN CHANGED",
        "permission.asked" => "PERMISSION ASKED",
        _ => "TRIGGERS",
    }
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
enum Mark {
    Named(SharedString, u32),
    Starts(u32),
    Asking,
}

/// One place of the conversation: what shows there, what the timeline
/// marks beside it, and, for the work of an agent where it starts with
/// it, the agent's name, on the work's own line.
#[derive(Clone, Debug)]
pub(super) struct Place {
    shown: Shown,
    mark: Option<Mark>,
    name: Option<SharedString>,
}

impl Place {
    /// The first entry the place shows, which stays the same as the
    /// place grows, as work does with each step.
    pub(super) fn first(&self) -> usize {
        match &self.shown {
            Shown::Entry(index) | Shown::Closing(index) => *index,
            Shown::Work(work) | Shown::Quiet(work) => work.start,
        }
    }

    /// The turns of the wakes that found nothing it shows, if it is a
    /// run of them.
    pub(super) fn quiet(&self) -> Option<Range<usize>> {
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
fn on_timeline(first: bool, mark: Option<Mark>, element: AnyElement) -> AnyElement {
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

/// The text of a speaker's name, and of what goes with it.
fn label() -> gpui::Div {
    div()
        .text_size(px(11.))
        .font_weight(FontWeight::SEMIBOLD)
        .text_color(rgb(FAINT))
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

/// What the human closes the work their last line left the agent on, in
/// one place, as the phone gathers it: what the agent showed, what it
/// decided on its own, against the plan it started with, and how the
/// checks went as its last turn ended, with those of the goal met.
#[derive(Debug, PartialEq, Eq)]
pub(super) struct Closing<'a> {
    /// The pictures and videos shown, by the indexes of their entries.
    pub shown: Vec<usize>,
    /// The steps the agent added and removed, as the plan stands last.
    pub decided: Option<(&'a [String], &'a [String])>,
    pub checks: Vec<&'a Check>,
}

/// What the human closes the work on, from what `entries` holds since
/// the human's last line: none before they sent one, or when the work
/// has nothing to close on.
pub(super) fn closing(entries: &[Entry]) -> Option<Closing<'_>> {
    let from = entries
        .iter()
        .rposition(|entry| matches!(entry, Entry::Human(_)))?;
    let mut closing = Closing {
        shown: Vec::new(),
        decided: None,
        checks: Vec::new(),
    };
    let mut ended: Option<&[Check]> = None;
    let mut met = Vec::new();
    for (index, entry) in entries.iter().enumerate().skip(from + 1) {
        match entry {
            Entry::Media { .. } | Entry::Shown { .. } => closing.shown.push(index),
            entry if PageShown::of(entry).is_some() => closing.shown.push(index),
            Entry::PlanChanged { added, removed } => {
                closing.decided = Some((added.as_slice(), removed.as_slice()));
            }
            Entry::Checks(checks) => ended = Some(checks),
            Entry::Event { on, checks } if on == "goal.met" => met.extend(checks),
            _ => {}
        }
    }
    closing.decided = closing
        .decided
        .filter(|(added, removed)| !added.is_empty() || !removed.is_empty());
    if let Some(ended) = ended {
        closing.checks.extend(ended);
        closing.checks.extend(met);
    }
    (!closing.shown.is_empty() || closing.decided.is_some() || !closing.checks.is_empty())
        .then_some(closing)
}

/// A part of the conversation that the human opens and closes: what the
/// entry at an index shows under its line, the work folded from the
/// entry at an index on, or the line of the tool call at an index under
/// the steps of its fold.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(super) enum Fold {
    Content(usize),
    Work(usize),
    /// The wakes that found nothing, folded from the entry at an index
    /// on.
    Quiet(usize),
    Step(usize),
    /// What one of what ran as a turn ended said, by its place among
    /// them, under their chips.
    Check(usize, usize),
}

/// The parts the human opened or closed, which show otherwise as they do
/// at first.
#[derive(Debug, Default)]
pub(super) struct Folds(HashSet<Fold>);

impl Folds {
    /// Whether `fold` is open, which it is at first when `at_first` is.
    pub(super) fn is_open(&self, fold: Fold, at_first: bool) -> bool {
        at_first != self.0.contains(&fold)
    }

    /// Opens `fold` if it is closed, or else closes it.
    fn flip(&mut self, fold: Fold) {
        if !self.0.remove(&fold) {
            self.0.insert(fold);
        }
    }

    /// Opens `fold`, which is closed at first.
    pub(super) fn open(&mut self, fold: Fold) {
        self.0.insert(fold);
    }
}

impl ChatView {
    /// The places of the conversation, in order: what each shows, and
    /// what the timeline marks beside it. Working them out reads the
    /// entries alone, so it is cheap; drawing them is not, and the list
    /// draws only the places in sight (see [`Self::render_on_line`]).
    pub(super) fn places_on_line(&self) -> Vec<Place> {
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
                // Where something else marks each wake, a run shows only
                // while the human opened it.
                Shown::Quiet(run)
                    if self.look == Look::Bubbles
                        && !self.folds.is_open(Fold::Quiet(run.start), false) =>
                {
                    continue;
                }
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

    /// Whether the chat shows what the human closes the work on: it waits
    /// for them after the work their last line left it, its agent works
    /// in the project, and not in a sketch's folder, and the work has
    /// something to close on.
    fn closes(&self) -> bool {
        let waits = match self.conversation.state() {
            State::Idle => true,
            State::Closed => self.row.again,
            _ => false,
        };
        waits
            && coxd::daemon::works_in_project(self.row.setup.as_ref())
            && closing(self.conversation.entries()).is_some()
    }

    /// What is at `at`, the place numbered `place` of the conversation, on
    /// the timeline.
    pub(super) fn render_on_line(
        &self,
        place: usize,
        at: Place,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let first = at.first();
        let Place { shown, mark, name } = at;
        let element = match shown {
            Shown::Entry(index) => {
                let entries = self.conversation.entries();
                match entries.get(index) {
                    Some(entry) => self.render_entry(index, entry, cx),
                    None => div().into_any_element(),
                }
            }
            Shown::Work(work) => self.render_work(work, name, cx),
            Shown::Quiet(turns) => self.render_quiet(turns, cx),
            Shown::Closing(index) => self.render_closing(index, cx),
        };
        let marked = self.marked == Some(first);
        // The list lays each place out on its own, so each keeps the
        // conversation's margins itself.
        div()
            .px(px(14.))
            .when(place == 0, |first| first.pt(px(16.)))
            .child(
                div()
                    .rounded(px(10.))
                    .when(marked, |place| place.bg(rgb(ACCENT_GROUND)))
                    .child(on_timeline(place == 0, mark, element)),
            )
            .into_any_element()
    }

    /// The card of what the agent waits on the human to answer, while it
    /// waits, as the conversation draws it, and under it the input of the
    /// human's own answer while that is open: for a place other than the
    /// conversation to show, its buttons answering as the conversation's
    /// do.
    pub fn render_asked(&mut self, cx: &mut Context<Self>) -> Option<AnyElement> {
        let at = self.conversation.asked_at()?;
        // The card's text takes the place of what a frame before laid out
        // of its entry, rather than piling up while the chat is not shown.
        self.reading.age(self.conversation.entries().len());
        let card = self.render_entry(at, &self.conversation.entries()[at], cx);
        Some(
            div()
                .flex()
                .flex_col()
                .gap_2()
                .child(card)
                .children(self.render_other_input(cx))
                .into_any_element(),
        )
    }

    /// Whether the entry at `index` is still arriving: the last of a turn
    /// that runs.
    fn is_arriving(&self, index: usize) -> bool {
        matches!(self.conversation.state(), State::Busy | State::Stopping)
            && index + 1 == self.conversation.entries().len()
    }

    /// What the chats the agent opened reported, each under a row of its
    /// name and how it stands: what it last said, and how CI ended on its
    /// pull requests. A click on a row closes what is under it and opens
    /// it again. What Cox tells the agent with the reports is the
    /// agent's, and not drawn.
    fn render_reports(
        &self,
        index: usize,
        reports: &[Report],
        writer: &mut Writer,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let fold = Fold::Content(index);
        let open = self.folds.is_open(fold, true);
        let rows = reports.iter().enumerate().map(|(at, report)| {
            let stands = match &report.stands {
                Stands::Ended => "Reported".to_owned(),
                Stands::Works => "At work".to_owned(),
                Stands::Asks(asking) => format!("Asks · {asking}"),
            };
            let row = div()
                .id(("report", index * 1000 + at))
                .debug_selector(move || format!("report-{index}-{at}"))
                .flex()
                .gap_2()
                .text_size(px(12.))
                .text_color(rgb(DIM))
                .cursor_pointer()
                .child(disclosure(Some(open)))
                .child(
                    div()
                        .flex_shrink_0()
                        .max_w_1_2()
                        .overflow_hidden()
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(rgb(FOREGROUND))
                        .child(ellipsis(report.name.clone())),
                )
                .child(div().min_w_0().overflow_hidden().child(ellipsis(stands)))
                .on_hint_click(cx.listener(move |view, _, _, cx| {
                    view.folds.flip(fold);
                    cx.notify();
                }));
            let said = report.said.as_deref().filter(|_| open).map(|said| {
                writer
                    .markdown(said)
                    .debug_selector(move || format!("report-said-{index}-{at}"))
            });
            let ci = report.ci.iter().filter(|_| open).map(|line| {
                div()
                    .text_size(px(12.))
                    .text_color(rgb(DIM))
                    .child(writer.plain(line, "\n\n"))
            });
            div().flex().flex_col().gap_1().child(row).child(
                div()
                    .pl(px(INDENT))
                    .flex()
                    .flex_col()
                    .gap_1()
                    .children(said)
                    .children(ci.collect::<Vec<_>>()),
            )
        });
        div()
            .debug_selector(move || format!("reports-{index}"))
            .flex()
            .flex_col()
            .gap_3()
            .children(rows.collect::<Vec<_>>())
            .into_any_element()
    }

    /// The wakes of `turns` that found nothing, on one muted row: which
    /// schedule woke the thread, when, and how many times. A click opens
    /// what their turns said under it.
    fn render_quiet(&self, turns: Range<usize>, cx: &mut Context<Self>) -> AnyElement {
        let entries = self.conversation.entries();
        let start = turns.start;
        let fold = Fold::Quiet(start);
        let open = self.folds.is_open(fold, false);
        let wakes: Vec<&conversation::Wake> = entries[turns.clone()]
            .iter()
            .filter_map(|entry| match entry {
                Entry::Wake(wake) => Some(wake),
                _ => None,
            })
            .collect();
        let row = div()
            .id(("quiet", start))
            .debug_selector(move || format!("quiet-{start}"))
            .flex()
            .items_center()
            .gap_2()
            .text_size(px(12.))
            .text_color(rgb(FAINT))
            .cursor_pointer()
            .hover(|style| style.text_color(rgb(DIM)))
            .child(disclosure(Some(open)))
            .child(conversation::quiet_note(
                &wakes,
                &jiff::tz::TimeZone::system(),
            ))
            .on_hint_click(cx.listener(move |view, _, _, cx| {
                view.folds.flip(fold);
                cx.notify();
            }));
        if self.look == Look::Bubbles {
            return Self::render_ruled_quiet(row, &wakes);
        }
        // The row of one wake alone is that wake's.
        let alone = wakes.len() == 1;
        let said = turns
            .filter(|&index| open && !(alone && index == start))
            .map(|index| self.render_entry(index, &entries[index], cx));
        div()
            .flex()
            .flex_col()
            .gap_2()
            .child(row)
            .child(
                div()
                    .pl(px(INDENT))
                    .flex()
                    .flex_col()
                    .gap_2()
                    .children(said),
            )
            .into_any_element()
    }

    /// The run of `wakes` that found nothing, opened from what marks each
    /// of them elsewhere, under `row`, which puts it away again and says
    /// so: each wake on a line, when it woke, what woke it, by name, and
    /// the chats one on chats tells of.
    fn render_ruled_quiet(
        row: gpui::Stateful<gpui::Div>,
        wakes: &[&conversation::Wake],
    ) -> AnyElement {
        let zone = jiff::tz::TimeZone::system();
        let hide = div()
            .flex_none()
            .h(px(20.))
            .px(px(8.))
            .flex()
            .items_center()
            .rounded(px(10.))
            .border_1()
            .border_color(rgb(BORDER))
            .text_size(px(11.))
            .text_color(rgb(DIM))
            .child("Hide");
        let lines = wakes.iter().map(|wake| {
            let (source, name) = match &wake.by {
                conversation::WokenBy::Schedule { name } => ("Schedule", name.clone()),
                conversation::WokenBy::Booked { why } => ("Booked", why.replace('\n', " ")),
                conversation::WokenBy::Chats { chats: 1, .. } => ("Chats", "1 chat".to_owned()),
                conversation::WokenBy::Chats { chats, .. } => ("Chats", format!("{chats} chats")),
            };
            let name = match wake.by.line() {
                Some(line) => format!("{name} · {line}"),
                None => name,
            };
            let at = jiff::Timestamp::from_millisecond(wake.at)
                .map_or_default(|at| at.to_zoned(zone.clone()).strftime("%H:%M").to_string());
            div()
                .flex()
                .items_center()
                .gap_2()
                .child(div().flex_none().w(px(36.)).text_color(rgb(DIM)).child(at))
                .child(
                    div()
                        .flex_none()
                        .px(px(6.))
                        .rounded(px(8.))
                        .border_1()
                        .border_color(rgb(BORDER))
                        .text_size(px(11.))
                        .child(source),
                )
                .child(div().flex_1().min_w_0().child(ellipsis(name)))
        });
        div()
            .flex()
            .flex_col()
            .gap_1()
            .child(row.child(div().flex_1()).child(hide))
            .child(
                div()
                    .pl(px(INDENT + 12.))
                    .flex()
                    .flex_col()
                    .gap_1()
                    .text_size(px(12.))
                    .text_color(rgb(FAINT))
                    .children(lines),
            )
            .into_any_element()
    }

    /// The work the agent did one after another, under a line that names
    /// who did it, `name`, where they start with it, and counts its steps,
    /// the tool calls, and tells how far its plan has gone. Closed, it
    /// shows each call as a chip of how it went, which opens the call's
    /// line under the chips, and the last thought, which shows as it
    /// arrives; open, it shows each entry on its line.
    fn render_work(
        &self,
        work: Range<usize>,
        name: Option<SharedString>,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let entries = self.conversation.entries();
        let fold = Fold::Work(work.start);
        let open = self.folds.is_open(fold, false);
        let calls: Vec<usize> = work
            .clone()
            .filter(|&index| matches!(entries[index], Entry::ToolCall { .. }))
            .collect();
        let thoughts = work
            .clone()
            .filter(|&index| matches!(entries[index], Entry::Thought(_)))
            .count();
        let plan = entries[work.clone()]
            .iter()
            .rev()
            .find_map(|entry| match entry {
                Entry::Plan(steps) => Some(steps),
                _ => None,
            });
        let mut told: Vec<String> = name.into_iter().map(String::from).collect();
        if !calls.is_empty() {
            told.push(counted(calls.len(), "step").to_uppercase());
        } else if thoughts > 0 {
            told.push(counted(thoughts, "thought").to_uppercase());
        }
        if let Some(steps) = plan {
            told.push(format!("PLAN {}", StepsDone::count(steps)));
        }
        let start = work.start;
        let header = label()
            .id(("work", start))
            .debug_selector(move || format!("work-{start}"))
            .flex()
            .gap_1p5()
            .cursor_pointer()
            .hover(|style| style.text_color(rgb(FOREGROUND)))
            .child(told.join(" · "))
            .child(disclosure(Some(open)).text_color(rgb(FAINT)))
            .on_hint_click(cx.listener(move |view, _, _, cx| {
                view.folds.flip(fold);
                cx.notify();
            }));
        let body = if open {
            work.map(|index| self.render_entry(index, &entries[index], cx))
                .collect()
        } else {
            let mut body = Vec::new();
            if !calls.is_empty() {
                let chips = calls.iter().map(|&index| self.render_step(index, cx));
                body.push(
                    div()
                        .flex()
                        .flex_wrap()
                        .gap(px(6.))
                        .children(chips)
                        .into_any_element(),
                );
            }
            body.extend(
                calls
                    .iter()
                    .filter(|&&index| self.folds.is_open(Fold::Step(index), false))
                    .map(|&index| self.render_entry(index, &entries[index], cx)),
            );
            let last_thought = work
                .rev()
                .find(|&index| matches!(entries[index], Entry::Thought(_)));
            body.extend(last_thought.map(|index| self.render_entry(index, &entries[index], cx)));
            body
        };
        div()
            .flex()
            .flex_col()
            .gap(px(6.))
            .child(header)
            .children(body)
            .into_any_element()
    }

    /// The tool call at `index` as a step of its fold: a chip with a mark
    /// of how it goes, a ring while it runs and then a dot, and its title,
    /// short, or for a command what the agent said it is for, or else its
    /// gist (see [`commands::called`]), which opens or closes the call's
    /// line, the command whole, under the chips.
    fn render_step(&self, index: usize, cx: &mut Context<Self>) -> AnyElement {
        let Entry::ToolCall {
            title,
            command,
            about,
            result,
            ..
        } = &self.conversation.entries()[index]
        else {
            return div().into_any_element();
        };
        let (shown, said) = step_title(title, *command, about.as_deref());
        let font = if said { UI_FONT } else { CODE_FONT };
        let (dot, ground, text) = match result {
            None => (LINK, RAISED, DIM),
            Some(ToolCallResult::Completed) => (ACCENT, RAISED, DIM),
            Some(ToolCallResult::Failed) => (FAILED_MARK, FAILED_GROUND, FAILED),
            Some(ToolCallResult::Cancelled) => (DISABLED, RAISED, FAINT),
        };
        let fold = Fold::Step(index);
        let open = self.folds.is_open(fold, false);
        div()
            .id(("step", index))
            .debug_selector(move || format!("step-{index}"))
            .flex()
            .items_center()
            .gap(px(6.))
            .h(px(26.))
            .px(px(10.))
            .max_w(px(320.))
            .rounded_full()
            .bg(rgb(ground))
            .border_1()
            .border_color(rgb(if open { BORDER_STRONG } else { ground }))
            .text_color(rgb(text))
            .text_size(px(12.))
            .font_family(font)
            .cursor_pointer()
            .hover(|style| style.border_color(rgb(BORDER_STRONG)))
            .child(
                // A ring while the call runs, filled once it has gone.
                div()
                    .flex_shrink_0()
                    .size(px(7.))
                    .rounded_full()
                    .border_1()
                    .border_color(rgb(dot))
                    .when(result.is_some(), |mark| mark.bg(rgb(dot))),
            )
            .child(
                div()
                    .min_w_0()
                    .overflow_hidden()
                    .child(ellipsis(SharedString::from(shown))),
            )
            .on_hint_click(cx.listener(move |view, _, _, cx| {
                view.folds.flip(fold);
                cx.notify();
            }))
            .into_any_element()
    }

    /// What runs as a turn ends, or as something else happens, on one
    /// line: `TURN END`, or what happened, as `what` names it, then a chip
    /// for the goal and each trigger, with a mark of how it went, which a
    /// click opens what it said under, once it ran.
    fn render_checks(
        &self,
        index: usize,
        what: &'static str,
        checks: &[Check],
        writer: &mut Writer,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let chips = checks.iter().enumerate().map(|(at, check)| {
            let fold = Fold::Check(index, at);
            let open = check.said.is_some() && self.folds.is_open(fold, false);
            check_chip(format!("check-{index}-{at}"), check)
                .border_color(rgb(if open { BORDER_STRONG } else { RAISED }))
                .when(check.said.is_some(), |chip| {
                    chip.cursor_pointer()
                        .hover(|style| style.border_color(rgb(BORDER_STRONG)))
                        .on_hint_click(cx.listener(move |view, _, _, cx| {
                            view.folds.flip(fold);
                            cx.notify();
                        }))
                })
        });
        let said = checks.iter().enumerate().filter_map(|(at, check)| {
            let said = check.said.as_ref()?;
            self.folds
                .is_open(Fold::Check(index, at), false)
                .then(|| Content::Text(said.clone()))
        });
        let said: Vec<Content> = said.collect();
        div()
            .debug_selector(move || format!("checks-{index}"))
            .flex()
            .flex_col()
            .gap_2()
            .child(
                div()
                    .flex()
                    .flex_wrap()
                    .items_center()
                    .gap(px(6.))
                    .child(label().mr_1().child(what))
                    .children(chips),
            )
            .children(render_content(index, &said, writer))
            .into_any_element()
    }

    /// What the human closes the work on, as [`closing`] gathers it, on a
    /// card after the conversation, whose entries number `entries`: what
    /// the agent showed, which a click opens on the stage, what it decided
    /// on its own, and how the checks went.
    fn render_closing(&self, entries: usize, cx: &mut Context<Self>) -> AnyElement {
        let all = self.conversation.entries();
        let Some(closing) = closing(all) else {
            return div().into_any_element();
        };
        let mut writer = self.reading.writer(entries);
        let part = |name: &'static str| label().child(name);
        let mut shows = Vec::new();
        // What changed where the chat works, as the stage's bar counts it,
        // which opens on "Changes", as on the phone.
        if let Some(changed) = self
            .stage()
            .and_then(|stage| stage.read(cx).changed_files())
        {
            shows.push(
                div()
                    .flex()
                    .flex_col()
                    .gap(px(6.))
                    .child(part("CHANGED"))
                    .child(render_changed(changed, cx))
                    .into_any_element(),
            );
        }
        if !closing.shown.is_empty() {
            let thumbnails = closing
                .shown
                .iter()
                .filter_map(|&index| render_tile(index, all.get(index)?, cx));
            shows.push(
                div()
                    .flex()
                    .flex_col()
                    .gap(px(6.))
                    .child(part("TO SEE"))
                    .child(div().flex().flex_wrap().gap(px(8.)).children(thumbnails))
                    .into_any_element(),
            );
        }
        if let Some((added, removed)) = closing.decided {
            shows.push(
                div()
                    .flex()
                    .flex_col()
                    .gap_1()
                    .child(part("DECIDED ON ITS OWN"))
                    .children(drift_steps(added, removed, &mut writer))
                    .into_any_element(),
            );
        }
        if !closing.checks.is_empty() {
            let passed = closing
                .checks
                .iter()
                .all(|check| check.state == CheckState::Passed);
            let chips = closing
                .checks
                .iter()
                .enumerate()
                .map(|(at, check)| check_chip(format!("closing-check-{at}"), check));
            shows.push(
                div()
                    .flex()
                    .flex_col()
                    .gap(px(6.))
                    .child(part(if passed { "CHECKS PASSED" } else { "CHECKS" }))
                    .child(div().flex().flex_wrap().gap(px(6.)).children(chips))
                    .into_any_element(),
            );
        }
        answer_card(
            OFFERING_TONE,
            card_head("✓", OFFERING_TONE, "Summary"),
            "since your last line",
            shows,
            std::iter::empty(),
        )
        .debug_selector(|| "closing".to_owned())
        .into_any_element()
    }

    /// The card that asks the human to log in, one of the ways of
    /// `options`, while the agent waits for it, and after, the way `chosen`.
    fn render_login(
        &self,
        index: usize,
        options: &[LoginOption],
        failed: Option<&str>,
        chosen: Option<usize>,
        writer: &mut Writer,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        if self.conversation.asked_at() == Some(index) {
            let title = conversation::login_title(failed);
            let names: Vec<String> = options.iter().map(conversation::login_label).collect();
            return render_asking(index, (&title, &[], &[]), &names, writer, cx);
        }
        let chosen = chosen
            .and_then(|chosen| options.get(chosen))
            .map_or("none", |option| option.name.as_str());
        div()
            .text_size(px(12.))
            .text_color(rgb(DIM))
            .child(writer.plain(&format!("Log in: {chosen}"), "\n\n"))
            .into_any_element()
    }

    /// What the human handed the chat with the line before, a chip each,
    /// or, for a picture, the picture, which a click opens: the picture,
    /// or where a chip is from, when it is a file or a page.
    fn render_attached_entry(
        index: usize,
        attached: &[Attachment],
        cx: &mut Context<Self>,
    ) -> AnyElement {
        div()
            .debug_selector(|| format!("attached-{index}"))
            .flex()
            .flex_wrap()
            .items_end()
            .gap(px(6.))
            .pb(px(12.))
            .children(attached.iter().enumerate().map(|(at, attachment)| {
                let link = link_of(attachment);
                let id = format!("attached-{index}-{at}");
                handed_shown(
                    SharedString::from(id.clone()).into(),
                    attachment,
                    Where::Conversation,
                )
                .debug_selector(move || id.clone())
                .on_hint_click(cx.listener(move |view, _, window, cx| {
                    if let Some(link) = &link {
                        view.show_link(link, window, cx);
                    }
                }))
            }))
            .into_any_element()
    }

    /// The entry at `index`, its text among the conversation's.
    fn render_entry(&self, index: usize, entry: &Entry, cx: &mut Context<Self>) -> AnyElement {
        self.write_entry(index, entry, self.reading.writer(index), cx)
    }

    /// The entry at `index`, its text written with `writer`, which says
    /// what text it is among: the conversation's, or that of what lies
    /// over it.
    #[expect(clippy::too_many_lines, reason = "one arm for each kind of entry")]
    pub(super) fn write_entry(
        &self,
        index: usize,
        entry: &Entry,
        mut writer: Writer,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        match entry {
            // A line of what the human handed alone: what they handed,
            // after it, is the line.
            Entry::Human(text) if text.trim().is_empty() => div().into_any_element(),
            Entry::Human(text) => div()
                .text_size(px(15.))
                .child(writer.plain(text, "\n\n"))
                .into_any_element(),
            Entry::Attached(attached) => Self::render_attached_entry(index, attached, cx),
            // Written on a step of the plan, from the Activity page,
            // whose thread there it is in.
            Entry::OnStep(on) => div()
                .debug_selector(|| format!("on-step-{index}"))
                .pb(px(12.))
                .text_size(px(12.))
                .text_color(rgb(DIM))
                .child(writer.plain(&format!("on the plan's step: {}", on.text), "\n\n"))
                .into_any_element(),
            // Sent in the human's place, so drawn in theirs, but as Cox's
            // notes are.
            Entry::Cox(text) => div()
                .debug_selector(|| format!("cox-{index}"))
                .text_size(px(12.))
                .text_color(rgb(DIM))
                .child(writer.plain(text, "\n\n"))
                .into_any_element(),
            // What the wake's line asks is the schedule's, in its file:
            // the row says which woke the thread, and when.
            Entry::Wake(wake) => div()
                .debug_selector(|| format!("wake-{index}"))
                .text_size(px(12.))
                .text_color(rgb(DIM))
                .child(writer.plain(
                    &conversation::woke_note(wake, &jiff::tz::TimeZone::system()),
                    "\n\n",
                ))
                .into_any_element(),
            Entry::Reports(reports) => self.render_reports(index, &reports.of, &mut writer, cx),
            Entry::Reply(text) => writer
                .running(self.runs(cx))
                .showing(
                    self.stage
                        .as_ref()
                        .map(|stage| std::rc::Rc::clone(&stage.diagrams)),
                )
                .markdown(text)
                .debug_selector(|| format!("reply-{index}"))
                .into_any_element(),
            Entry::ToolCall {
                id,
                title,
                content,
                result,
                ..
            } => {
                let (mark, color) = match result {
                    None => ("●", LINK),
                    Some(ToolCallResult::Completed) => ("✓", ACCENT),
                    Some(ToolCallResult::Failed) => ("✗", FAILED),
                    Some(ToolCallResult::Cancelled) => ("–", DIM),
                };
                let fold = Fold::Content(index);
                // The output of a call that failed tells why.
                let open = self
                    .folds
                    .is_open(fold, *result == Some(ToolCallResult::Failed));
                let opens = (!content.is_empty()).then_some(open);
                let line = line_of(index, opens, (mark, color), title, &mut writer);
                let line = line.child(flow_button(index, id, cx));
                let line = folding(line, opens.map(|_| fold), cx);
                div()
                    .flex()
                    .flex_col()
                    .gap_1()
                    .child(line)
                    .when(open, |call| {
                        call.children(render_content(index, content, &mut writer))
                    })
                    .into_any_element()
            }
            Entry::Thought(text) => self.render_thought(index, text, &mut writer, cx),
            Entry::Plan(steps) => self.render_plan_entry(index, steps, cx),
            Entry::PlanChanged { added, removed } => render_drift(
                index,
                (added, removed),
                drift_revision(self.conversation.entries(), index),
                &mut writer,
            ),
            Entry::PlanRevised(revision) => self.render_revision(index, revision, &mut writer, cx),
            Entry::Proposal(proposal) => render_proposal(index, proposal, &mut writer, cx),
            Entry::Keep { why, kept, .. } => render_keep(index, why, *kept, &mut writer, cx),
            Entry::Media {
                file,
                kind,
                from,
                caption,
                size,
            } => render_media(index, (file, *kind, from, caption.as_deref()), *size, cx),
            Entry::Shown {
                path,
                markdown,
                lines,
                ..
            } => render_shown(index, path, *markdown, *lines, cx),
            Entry::MapShown { .. } | Entry::TraceShown { .. } | Entry::ContractShown { .. } => {
                PageShown::of(entry).map_or_else(
                    || div().into_any_element(),
                    |shown| render_page_shown(index, shown, cx),
                )
            }
            Entry::Commits(commits) => render_commits(index, commits, cx),
            Entry::Checks(checks) => self.render_checks(index, "TURN END", checks, &mut writer, cx),
            Entry::Event { on, checks } => {
                self.render_checks(index, event_label(on), checks, &mut writer, cx)
            }
            Entry::Note(text) | Entry::Compacted(text) | Entry::Aside(text) => div()
                .text_size(px(12.))
                .text_color(rgb(DIM))
                .child(writer.noted(text, "\n\n"))
                .into_any_element(),
            Entry::Switched { from, to } => div()
                .text_size(px(12.))
                .text_color(rgb(DIM))
                .child(writer.plain(&conversation::switched_note(from, to), "\n\n"))
                .into_any_element(),
            Entry::Login {
                options,
                failed,
                chosen,
            } => self.render_login(index, options, failed.as_deref(), *chosen, &mut writer, cx),
            Entry::Question {
                message,
                questions,
                answer,
                ..
            } => self.render_question(index, message, questions, answer.as_ref(), &mut writer, cx),
            Entry::Permission {
                title,
                content,
                options,
                chosen,
                by_setup,
                gathered,
                ..
            } => {
                if self.conversation.asked_at() == Some(index) {
                    let asked = (title.as_str(), content.as_slice(), gathered.as_slice());
                    render_asking(index, asked, options, &mut writer, cx)
                } else {
                    let answer = chosen
                        .and_then(|chosen| options.get(chosen))
                        .map_or("no answer", String::as_str);
                    // The human sees that they were not asked, and why.
                    let answer = if *by_setup {
                        format!("{answer}, as the chat is set up")
                    } else {
                        answer.to_owned()
                    };
                    let asked = (title.as_str(), content.as_slice(), gathered.as_slice());
                    self.render_answered(index, asked, answer, &mut writer, cx)
                }
            }
        }
    }

    /// The questions the agent asks, `message` saying what: while it waits
    /// on the human, a card of each question's options, to click, with
    /// room for their own words where it takes them, and a way to decline;
    /// once answered, a line of what they answered.
    fn render_question(
        &self,
        index: usize,
        message: &str,
        questions: &[Question],
        answer: Option<&QuestionAnswer>,
        writer: &mut Writer,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        if self.conversation.asked_at() != Some(index) {
            let said =
                answer.map_or_else(|| "no answer".to_owned(), |answer| answer.said(questions));
            return line_of(index, None, ("?", ASKING), message, writer)
                .debug_selector(move || format!("question-{index}"))
                .child(
                    div()
                        .flex_shrink_0()
                        .max_w(px(280.))
                        .text_color(rgb(DIM))
                        .child(ellipsis(SharedString::from(said))),
                )
                .into_any_element();
        }
        let picked = self.picked(index);
        let by_a_click = self.answered_by_a_click();
        let head = line_of(index, None, ("?", ASKING), message, writer);
        let shows: Vec<AnyElement> = questions
            .iter()
            .enumerate()
            .map(|(at, question)| {
                let picked = picked.get(at).cloned().unwrap_or_default();
                render_one_question(index, at, question, &picked, by_a_click, writer, cx)
            })
            .collect();
        let send = (!by_a_click).then(|| {
            answer_button(
                ("question-send", index),
                format!("question-send-{index}"),
                "Send",
                true,
                ASKING_TONE,
            )
            .on_hint_click(cx.listener(move |view, _, window, cx| {
                view.send_answer(index, window, cx);
            }))
        });
        let decline = answer_button(
            ("question-decline", index),
            format!("question-decline-{index}"),
            "Decline",
            false,
            ASKING_TONE,
        )
        .on_hint_click(cx.listener(|view, _, window, cx| {
            view.decline_questions(window, cx);
        }));
        answer_card(
            ASKING_TONE,
            head,
            "waiting for you",
            shows,
            send.into_iter().chain([decline]),
        )
        .debug_selector(move || format!("question-{index}"))
        .into_any_element()
    }

    /// A permission request answered with `answer`, on a line that opens
    /// to what was asked, if the request showed something.
    fn render_answered(
        &self,
        index: usize,
        (title, content, gathered): (&str, &[Content], &[Check]),
        answer: String,
        writer: &mut Writer,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        // What was asked was read when it was answered.
        let fold = Fold::Content(index);
        let open = self.folds.is_open(fold, false);
        let opens = (!content.is_empty() || !gathered.is_empty()).then_some(open);
        let line = line_of(index, opens, ("?", ASKING), title, writer).child(
            div()
                .flex_shrink_0()
                .text_color(rgb(DIM))
                .child(SharedString::from(answer)),
        );
        let line = folding(line, opens.map(|_| fold), cx);
        div()
            .flex()
            .flex_col()
            .gap_1()
            .child(line)
            .when(open, |asked| {
                asked
                    .children(render_gathered(index, gathered, writer))
                    .children(render_content(index, content, writer))
            })
            .into_any_element()
    }

    /// What the agent thought, as an aside: its start, in italics on a
    /// line of its own, which opens to all of it.
    fn render_thought(
        &self,
        index: usize,
        text: &str,
        writer: &mut Writer,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let fold = Fold::Content(index);
        // What the agent is thinking shows as it thinks it.
        let open = self.folds.is_open(fold, self.is_arriving(index));
        let line = div()
            .id(("line", index))
            .debug_selector(move || format!("line-{index}"))
            .flex()
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .overflow_hidden()
                    .child(ellipsis(if open {
                        "Thinking".to_owned()
                    } else {
                        text.lines().next().unwrap_or_default().to_owned()
                    })),
            );
        div()
            .flex()
            .flex_col()
            .gap_1()
            .italic()
            .text_size(px(13.))
            .text_color(rgb(FAINT))
            .child(
                // An aside, which only its text marks as one to open.
                line.cursor_pointer()
                    .hover(|style| style.text_color(rgb(DIM)))
                    .on_hint_click(cx.listener(move |view, _, _, cx| {
                        view.folds.flip(fold);
                        cx.notify();
                    })),
            )
            .when(open, |thought| thought.child(writer.markdown(text)))
            .into_any_element()
    }

    /// A receipt of how the plan changed from the one before it, on a
    /// line that tells how many steps came and went and how much of the
    /// plan was done before and after, in amber once less is, opening to
    /// the steps.
    fn render_revision(
        &self,
        index: usize,
        revision: &Revision,
        writer: &mut Writer,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let fold = Fold::Content(index);
        let open = self.folds.is_open(fold, false);
        let line = div()
            .id(("line", index))
            .debug_selector(move || format!("line-{index}"))
            .flex()
            .gap_2()
            .text_color(rgb(DIM))
            .child(disclosure(Some(open)))
            .child(div().flex_shrink_0().child("≡"))
            .child(
                div()
                    .debug_selector(move || format!("plan-revised-{index}"))
                    .text_color(rgb(revision_color(revision)))
                    .child(format!("Plan {}", revision.headline())),
            );
        div()
            .flex()
            .flex_col()
            .gap_1()
            .child(folding(line, Some(fold), cx))
            .when(open, |plan| {
                plan.child(
                    div()
                        .pl(px(INDENT))
                        .flex()
                        .flex_col()
                        .gap_1()
                        .children(revision_steps(revision, ASKING, writer)),
                )
            })
            .into_any_element()
    }

    /// The plan the agent worked to, on a line that tells how far it went,
    /// opening to its steps.
    fn render_plan_entry(
        &self,
        index: usize,
        steps: &[Step],
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let fold = Fold::Content(index);
        let open = self.folds.is_open(fold, false);
        let line = div()
            .id(("line", index))
            .debug_selector(move || format!("line-{index}"))
            .flex()
            .gap_2()
            .text_color(rgb(DIM))
            .child(disclosure(Some(open)))
            .child(div().flex_shrink_0().child("≡"))
            .child(format!("Plan {}", StepsDone::count(steps)));
        div()
            .flex()
            .flex_col()
            .gap_1()
            .child(folding(line, Some(fold), cx))
            .when(open, |plan| plan.child(render_steps(steps).pl(px(INDENT))))
            .into_any_element()
    }
}

/// The color a receipt of how the plan changed tells it in: amber once
/// less of the plan is done than before, as what the human would ask
/// about, and dim otherwise.
pub(super) fn revision_color(revision: &Revision) -> u32 {
    if revision.dropped() { ASKING } else { DIM }
}

/// The steps a receipt of how the plan changed tells, as
/// [`ChatView::render_revision`] and [`render_drift`] show them: each
/// that came, in `added`'s color, went, reworded, and was undone, then
/// how far the plan went before and after.
fn revision_steps(revision: &Revision, added: u32, writer: &mut Writer) -> Vec<gpui::Div> {
    let step = |mark: &'static str, color: u32, text: &str, writer: &mut Writer| {
        div()
            .flex()
            .gap_2()
            .text_size(px(13.))
            .text_color(rgb(color))
            .child(div().flex_shrink_0().w(px(10.)).child(mark))
            .child(div().flex_1().min_w_0().child(writer.plain(text, "\n")))
    };
    let mut steps: Vec<gpui::Div> = Vec::new();
    for text in &revision.added {
        steps.push(step("+", added, text, writer));
    }
    for text in &revision.removed {
        steps.push(step("−", DIM, text, writer));
    }
    for reworded in &revision.reworded {
        let text = format!("{} → {}", reworded.from, reworded.to);
        steps.push(step("~", DIM, &text, writer));
    }
    for text in &revision.undone {
        steps.push(step(
            "↺",
            ASKING,
            &format!("{text} (no longer done)"),
            writer,
        ));
    }
    steps.push(
        div()
            .text_size(px(12.))
            .text_color(rgb(FAINT))
            .child(format!(
                "{} → {} steps done",
                revision.before, revision.after
            )),
    );
    steps
}

/// How the plan differs from the one the human left the agent to: each
/// step `added`, in amber, as what the agent decided on its own, and each
/// it `removed`, dimmer; with the receipt of the change that told it, if
/// it wrote one, which shows on no line of its own (see [`shown`]): how
/// much of the plan was done before and after, in amber once less is,
/// and what the receipt tells past the steps above, as a step reworded
/// or undone.
fn render_drift(
    index: usize,
    (added, removed): (&[String], &[String]),
    revision: Option<&Revision>,
    writer: &mut Writer,
) -> AnyElement {
    let progress = revision.map(|revision| {
        div()
            .debug_selector(move || format!("plan-changed-progress-{index}"))
            .text_color(rgb(if revision.dropped() { ASKING } else { FAINT }))
            .child(format!("· {}", revision.progress()))
    });
    let past = revision.map(|revision| revision.past_drift(added, removed));
    div()
        .debug_selector(move || format!("plan-changed-{index}"))
        .flex()
        .flex_col()
        .gap_1()
        .child(
            label()
                .flex()
                .gap_1()
                .child("PLAN CHANGED")
                .children(progress),
        )
        .children(drift_steps(added, removed, writer))
        .children(
            past.iter()
                .flat_map(|past| revision_steps(past, DIM, writer)),
        )
        .into_any_element()
}

/// The receipt of how the plan changed that the same change wrote with
/// the drift at `index`, one right after the other, if it wrote one: the
/// drift's card tells it.
pub(super) fn drift_revision(entries: &[Entry], index: usize) -> Option<&Revision> {
    match index.checked_sub(1).and_then(|at| entries.get(at)) {
        Some(Entry::PlanRevised(revision))
            if matches!(entries.get(index), Some(Entry::PlanChanged { .. })) =>
        {
            Some(revision)
        }
        _ => None,
    }
}

/// The steps of how the plan differs from the one the human left the
/// agent to, as [`render_drift`] shows them.
fn drift_steps(added: &[String], removed: &[String], writer: &mut Writer) -> Vec<gpui::Div> {
    let step = |mark: &'static str, color: u32, text: &str, writer: &mut Writer| {
        div()
            .flex()
            .gap_2()
            .text_size(px(13.))
            .text_color(rgb(color))
            .child(div().flex_shrink_0().w(px(10.)).child(mark))
            .child(div().flex_1().min_w_0().child(writer.plain(text, "\n")))
    };
    let mut steps: Vec<gpui::Div> = added
        .iter()
        .map(|text| step("+", ASKING, text, writer))
        .collect();
    steps.extend(removed.iter().map(|text| step("−", DIM, text, writer)));
    if steps.is_empty() {
        steps.push(step(
            "=",
            DIM,
            "The plan is back to the one the line started with.",
            writer,
        ));
    }
    steps
}

/// A chip of one of what ran as a turn ended, `check`, which a test finds
/// as `selector`: its name, after a ring while it waits or runs, and a
/// dot once it went: passed, found something, or could not run.
/// The commits the agent made in a turn, at `index`, as chips on a line,
/// each of which a click shows on the stage's "Changes" of the folder the
/// chat worked in, as what the commit changed.
fn render_commits(
    index: usize,
    commits: &[cox_core::entry::Committed],
    cx: &mut Context<ChatView>,
) -> AnyElement {
    let chips = commits.iter().enumerate().map(|(at, commit)| {
        let selector = format!("commit-{index}-{at}");
        let (folder, name, id) = (
            commit.folder.clone(),
            commit.repository.clone(),
            commit.id.clone(),
        );
        div()
            .id(SharedString::from(selector.clone()))
            .debug_selector(move || selector)
            .flex()
            .items_center()
            .gap(px(6.))
            .h(px(24.))
            .px(px(10.))
            .max_w(px(320.))
            .rounded_full()
            .bg(rgb(RAISED))
            .border_1()
            .border_color(rgb(RAISED))
            .text_size(px(12.))
            .cursor_pointer()
            .hover(|style| style.border_color(rgb(BORDER_STRONG)))
            .child(
                div()
                    .flex_shrink_0()
                    .size(px(7.))
                    .rounded_full()
                    .bg(rgb(ACCENT)),
            )
            .child(
                div()
                    .flex_shrink_0()
                    .font_family(CODE_FONT)
                    .text_color(rgb(FAINT))
                    .child(commit.short().to_owned()),
            )
            .children(commit.repository.clone().map(|name| {
                div()
                    .flex_shrink_0()
                    .font_family(CODE_FONT)
                    .text_color(rgb(FAINT))
                    .child(name)
            }))
            .children(commit.amended.is_some().then(|| {
                div()
                    .flex_shrink_0()
                    .text_color(rgb(ASKING))
                    .child("amended")
            }))
            .child(
                div()
                    .min_w_0()
                    .overflow_hidden()
                    .text_color(rgb(DIM))
                    .child(ellipsis(commit.subject.clone())),
            )
            .child(
                div()
                    .flex_shrink_0()
                    .child(crate::stage::changes::counts(commit.added, commit.removed)),
            )
            .on_hint_click(cx.listener(move |view, _, window, cx| {
                if let Some(stage) = view.stage() {
                    let (folder, name, id) = (folder.clone(), name.clone(), id.clone());
                    stage.update(cx, |stage, cx| {
                        stage.show_commit(&folder, name, id, window, cx);
                    });
                }
            }))
    });
    div()
        .debug_selector(move || format!("commits-{index}"))
        .flex()
        .flex_wrap()
        .items_center()
        .gap(px(6.))
        .child(label().mr_1().child("COMMITTED"))
        .children(chips)
        .into_any_element()
}

fn check_chip(selector: String, check: &Check) -> Stateful<gpui::Div> {
    let (dot, filled, text) = match check.state {
        CheckState::Waiting => (DISABLED, false, FAINT),
        CheckState::Running => (LINK, false, DIM),
        CheckState::Passed => (ACCENT, true, DIM),
        CheckState::Failed => (ASKING, true, DIM),
        CheckState::Broken => (FAILED_MARK, true, FAILED),
    };
    div()
        .id(SharedString::from(selector.clone()))
        .debug_selector(move || selector)
        .flex()
        .items_center()
        .gap(px(6.))
        .h(px(24.))
        .px(px(10.))
        .max_w(px(240.))
        .rounded_full()
        .bg(rgb(RAISED))
        .border_1()
        .border_color(rgb(RAISED))
        .text_color(rgb(text))
        .text_size(px(12.))
        .font_family(CODE_FONT)
        .child(
            div()
                .flex_shrink_0()
                .size(px(7.))
                .rounded_full()
                .border_1()
                .border_color(rgb(dot))
                .when(filled, |mark| mark.bg(rgb(dot))),
        )
        .child(
            div()
                .min_w_0()
                .overflow_hidden()
                .child(ellipsis(SharedString::from(check.name.clone()))),
        )
}

/// The colors of a card that waits for the human to answer: in amber
/// for what asks them, as a permission request, and in the accent for
/// what Cox or the agent offers them, as a goal to set.
#[derive(Clone, Copy)]
struct Tone {
    /// The mark at the card's head, its tag, and the first button.
    mark: u32,
    ground: u32,
    edge: u32,
    /// The buttons but the first.
    button: u32,
}

const ASKING_TONE: Tone = Tone {
    mark: ASKING,
    ground: ASKING_GROUND,
    edge: ASKING_EDGE,
    button: ASKING_BUTTON,
};

const OFFERING_TONE: Tone = Tone {
    mark: ACCENT,
    ground: OFFERING_GROUND,
    edge: OFFERING_EDGE,
    button: OFFERING_BUTTON,
};

/// A card in `tone` that waits for the human: `head` at its top, with
/// `tag` at its right, what it shows, and `buttons` along its foot, if it
/// has any.
fn answer_card(
    tone: Tone,
    head: impl IntoElement,
    tag: &'static str,
    shows: impl IntoIterator<Item = AnyElement>,
    buttons: impl IntoIterator<Item = Stateful<gpui::Div>>,
) -> gpui::Div {
    div()
        .flex()
        .flex_col()
        .gap(px(12.))
        .p(px(14.))
        .rounded(px(14.))
        .bg(rgb(tone.ground))
        .border_1()
        .border_color(rgb(tone.edge))
        .shadow(depth::shadows(CONTROL))
        .child(
            div()
                .flex()
                .items_start()
                .gap_2()
                .child(div().flex_1().min_w_0().child(head))
                .child(
                    div()
                        .flex_shrink_0()
                        .text_size(px(12.))
                        .text_color(rgb(tone.mark))
                        .child(tag),
                ),
        )
        .children(shows)
        .children(
            Some(buttons.into_iter().collect::<Vec<_>>())
                .filter(|buttons| !buttons.is_empty())
                .map(|buttons| div().flex().gap(px(6.)).children(buttons)),
        )
}

/// A button of a card in `tone`, which a test finds as `selector`: the
/// first, which the human most likely answers, stands out.
fn answer_button(
    id: impl Into<gpui::ElementId>,
    selector: String,
    label: impl IntoElement,
    first: bool,
    tone: Tone,
) -> Stateful<gpui::Div> {
    div()
        .id(id)
        .debug_selector(move || selector)
        .flex_1()
        .min_w_0()
        .h(px(34.))
        .px_2()
        .flex()
        .items_center()
        .justify_center()
        .rounded(px(10.))
        .text_size(px(13.))
        .cursor_pointer()
        .map(|button| {
            if first {
                button
                    .bg(rgb(tone.mark))
                    .border_1()
                    .border_color(rgba(PRIMARY_EDGE))
                    .shadow(depth::shadows(CONTROL))
                    .text_color(rgb(GROUND))
                    .font_weight(FontWeight::SEMIBOLD)
                    .hover(|style| style.opacity(0.9))
            } else {
                button
                    .bg(rgb(tone.button))
                    .stand(CONTROL)
                    .text_color(rgb(FOREGROUND))
                    .hover(|style| style.bg(rgb(tone.edge)))
            }
        })
        .child(label)
}

/// The head of a card that waits for the human: its mark, in the card's
/// tone, and what it is.
fn card_head(mark: &'static str, tone: Tone, what: impl IntoElement) -> gpui::Div {
    div()
        .flex()
        .gap_2()
        .child(div().flex_shrink_0().text_color(rgb(tone.mark)).child(mark))
        .child(div().flex_1().min_w_0().child(what))
}

/// How big the icon an agent proposes for its project is drawn on the
/// card that proposes it, square.
const PROPOSED_ICON: f32 = 64.;

/// How big that icon is drawn on the line the card leaves once the human
/// answered it, square.
const ANSWERED_ICON: f32 = 16.;

/// The icon kept as `file`, as the rail draws a project's, rounded,
/// `size` points square.
fn icon_of(file: &str, size: f32) -> Option<AnyElement> {
    let (path, _) = coxd::media::kept(file)?;
    Some(
        gpui::img(path)
            .size(px(size))
            .flex_shrink_0()
            .rounded(px(size / 4.))
            .into_any_element(),
    )
}

/// What the agent proposed: while the human has not answered it, a card
/// that shows it as its kind does, with why the agent proposes it, and
/// buttons to carry it out, to change it first, for a goal, or to let it
/// be; then a line that says what they did.
fn render_proposal(
    index: usize,
    Proposal {
        proposed,
        why,
        answer,
    }: &Proposal,
    writer: &mut Writer,
    cx: &mut Context<ChatView>,
) -> AnyElement {
    let goal = match proposed {
        Proposed::Goal(goal) => {
            Goal::parse(goal).map_or_else(|| goal.clone(), |goal| conversation::line(&goal))
        }
        _ => String::new(),
    };
    let (mark, selector, title) = match proposed {
        Proposed::Goal(_) => ("◎", "proposal", format!("Proposed goal: {goal}")),
        Proposed::Name(name) => ("✎", "name-proposal", format!("Proposed name: {name}")),
        Proposed::About(about) => (
            "✎",
            "about-proposal",
            format!("What the project is: {about}"),
        ),
        Proposed::Icon { from, .. } => (
            "✎",
            "icon-proposal",
            format!("Proposed icon, from `{from}`"),
        ),
        Proposed::Project { name, .. } => {
            ("✦", "project-proposal", format!("Proposed project: {name}"))
        }
    };
    let selector = move || format!("{selector}-{index}");
    if let Some(answer) = answer {
        let done = match (proposed, answer) {
            (_, Answer::Dismissed) => "let be",
            (Proposed::Goal(_), Answer::Changed) => "changed, and set",
            (Proposed::Name(_), _) => "renamed",
            (Proposed::Project { .. }, _) => "made",
            (Proposed::Goal(_) | Proposed::About(_) | Proposed::Icon { .. }, _) => "set",
        };
        let icon = match proposed {
            Proposed::Icon { file, .. } => icon_of(file, ANSWERED_ICON),
            _ => None,
        };
        return line_of(index, None, (mark, LINK), &title, writer)
            .debug_selector(selector)
            .children(icon)
            .child(div().flex_shrink_0().text_color(rgb(DIM)).child(done))
            .into_any_element();
    }
    let (head, tag, (set, set_label), dismiss) = card_words(proposed);
    let button = |name: &'static str, label: &'static str, first: bool| {
        let id = format!("{name}-{index}");
        answer_button(
            SharedString::from(id.clone()),
            id,
            label,
            first,
            OFFERING_TONE,
        )
    };
    let change = matches!(proposed, Proposed::Goal(_)).then(|| {
        button("change-goal", "Change…", false).on_hint_click(cx.listener(
            move |view, _, window, cx| {
                view.change_proposal(index, window, cx);
            },
        ))
    });
    let buttons = [
        Some(
            button(set, set_label, true).on_hint_click(cx.listener(move |view, _, _, cx| {
                view.answer_proposal(index, Answer::Set, cx);
            })),
        ),
        change,
        Some(button(dismiss, "Dismiss", false).on_hint_click(cx.listener(
            move |view, _, _, cx| {
                view.answer_proposal(index, Answer::Dismissed, cx);
            },
        ))),
    ];
    answer_card(
        OFFERING_TONE,
        card_head(mark, OFFERING_TONE, head),
        tag,
        render_proposed(proposed, &goal, why.as_deref(), writer),
        buttons.into_iter().flatten(),
    )
    .debug_selector(selector)
    .into_any_element()
}

/// What the card of what was proposed says, as its kind does: its head,
/// the tag at its right, the button that carries it out, by its name and
/// label, and the name of the one that lets it be.
fn card_words(
    proposed: &Proposed,
) -> (
    &'static str,
    &'static str,
    (&'static str, &'static str),
    &'static str,
) {
    match proposed {
        Proposed::Goal(_) => (
            "Proposed goal",
            "for you to set",
            ("set-goal", "Set goal"),
            "dismiss-goal",
        ),
        Proposed::Name(_) => (
            "Proposed name",
            "for the project, and its folder",
            ("rename-project", "Rename"),
            "dismiss-name",
        ),
        Proposed::About(_) => (
            "About the project",
            "each chat is told it first",
            ("set-about", "Set"),
            "dismiss-about",
        ),
        Proposed::Icon { .. } => (
            "Proposed icon",
            "for the project, on the rail",
            ("set-icon", "Set"),
            "dismiss-icon",
        ),
        Proposed::Project { .. } => (
            "Proposed project",
            "this chat moves into it",
            ("make-project", "Make project"),
            "dismiss-project",
        ),
    }
}

/// What the card of what was proposed shows: the goal as `goal` reads
/// it, a name, what the project is, or the icon; then `why` the agent
/// proposes it, if it said, and, of a project, the sketch whose files go
/// into it, if any.
fn render_proposed(
    proposed: &Proposed,
    goal: &str,
    why: Option<&str>,
    writer: &mut Writer,
) -> impl Iterator<Item = AnyElement> {
    let named = |name: &str| {
        div()
            .text_size(px(14.))
            .font_weight(FontWeight::SEMIBOLD)
            .child(SharedString::from(name.to_owned()))
            .into_any_element()
    };
    let shown = match proposed {
        Proposed::Goal(_) => writer.markdown(goal).into_any_element(),
        Proposed::Name(name) | Proposed::Project { name, .. } => named(name),
        Proposed::About(about) => div()
            .text_size(px(14.))
            .child(writer.markdown(about))
            .into_any_element(),
        Proposed::Icon { file, from } => div()
            .flex()
            .items_center()
            .gap_3()
            .children(icon_of(file, PROPOSED_ICON))
            .child(
                div()
                    .min_w_0()
                    .text_size(px(12.))
                    .text_color(rgb(DIM))
                    .child(ellipsis(SharedString::from(from.clone()))),
            )
            .into_any_element(),
    };
    let why = why.map(|why| {
        div()
            .text_size(px(12.))
            .text_color(rgb(DIM))
            .child(writer.markdown(why))
            .into_any_element()
    });
    let sketch = match proposed {
        Proposed::Project {
            sketch_name: Some(sketch),
            ..
        } => Some(
            div()
                .text_size(px(12.))
                .text_color(rgb(DIM))
                .child(SharedString::from(format!(
                    "The files of the sketch \u{201c}{sketch}\u{201d} go into it, as its \
                     directory."
                )))
                .into_any_element(),
        ),
        _ => None,
    };
    [Some(shown), why, sketch].into_iter().flatten()
}

/// Cox's card asking the human whether to keep what a chat learned in
/// the wiki, at the milestone `why` says, with "Save to wiki" and "Not
/// now", or, once they chose, a line saying which.
fn render_keep(
    index: usize,
    why: &str,
    kept: Option<bool>,
    writer: &mut Writer,
    cx: &mut Context<ChatView>,
) -> AnyElement {
    let title = format!("{why} Keep it in the wiki?");
    if let Some(kept) = kept {
        let answer = if kept { "asked to save" } else { "not now" };
        return line_of(index, None, ("✎", LINK), &title, writer)
            .debug_selector(move || format!("keep-{index}"))
            .child(div().flex_shrink_0().text_color(rgb(DIM)).child(answer))
            .into_any_element();
    }
    let button = |name: &'static str, label: &'static str, first: bool| {
        let id = format!("{name}-{index}");
        answer_button(
            SharedString::from(id.clone()),
            id,
            label,
            first,
            OFFERING_TONE,
        )
    };
    let buttons = [
        button("keep-in-wiki", "Save to wiki", true).on_hint_click(cx.listener(
            move |view, _, _, cx| {
                view.answer_keep(index, true, cx);
            },
        )),
        button("keep-not-now", "Not now", false).on_hint_click(cx.listener(
            move |view, _, _, cx| {
                view.answer_keep(index, false, cx);
            },
        )),
    ];
    let shows = [div()
        .text_color(rgb(DIM))
        .child(writer.plain(
            "Keep what was learned in the wiki, for the agents of every project to find again?",
            "\n\n",
        ))
        .into_any_element()];
    answer_card(
        OFFERING_TONE,
        card_head("✎", OFFERING_TONE, writer.plain(why, "\n")),
        "keep it?",
        shows,
        buttons,
    )
    .debug_selector(move || format!("keep-{index}"))
    .into_any_element()
}

/// The permission request the agent waits on: what it asks to do, and
/// its options, to click, or to choose by their numbers.
fn render_asking(
    index: usize,
    (title, content, gathered): (&str, &[Content], &[Check]),
    options: &[String],
    writer: &mut Writer,
    cx: &mut Context<ChatView>,
) -> AnyElement {
    let options = options.iter().enumerate().map(|(i, name)| {
        answer_button(
            ("option", i),
            format!("option-{}", i + 1),
            div()
                .overflow_hidden()
                .child(ellipsis(SharedString::from(format!("{} · {name}", i + 1)))),
            i == 0,
            ASKING_TONE,
        )
        .on_hint_click(cx.listener(move |view, _, _, cx| view.choose(i, cx)))
    });
    let head = line_of(index, None, ("?", ASKING), title, writer);
    // What the triggers gathered is what the human reads first.
    let shows = render_gathered(index, gathered, writer)
        .into_iter()
        .chain(render_content(index, content, writer));
    let gathering = gathered
        .iter()
        .any(|check| check.state == CheckState::Running);
    let tag = if gathering {
        "gathering"
    } else {
        "waiting for you"
    };
    answer_card(ASKING_TONE, head, tag, shows, options).into_any_element()
}

/// One of the questions the agent asks, the one at `at` on the card of
/// the entry at `index`: its header and text, if it has them, its options,
/// each with what it means, those `picked` lit, numbered when a click
/// answers it, and a button to write the human's own answer, with what
/// they wrote, where it takes one.
fn render_one_question(
    index: usize,
    at: usize,
    question: &Question,
    picked: &Picked,
    by_a_click: bool,
    writer: &mut Writer,
    cx: &mut Context<ChatView>,
) -> AnyElement {
    let header = question.header.as_deref().map(|header| {
        div()
            .text_size(px(11.))
            .font_weight(FontWeight::SEMIBOLD)
            .text_color(rgb(ASKING))
            .child(header.to_uppercase())
    });
    let text = question
        .text
        .as_deref()
        .map(|text| div().child(writer.plain(text, "\n")));
    let options = question.options.iter().enumerate().map(|(option, choice)| {
        let lit = picked.chosen.contains(&option);
        let label = if by_a_click {
            format!("{} · {}", option + 1, choice.label)
        } else {
            let mark = match (question.multiple, lit) {
                (true, true) => "☑",
                (true, false) => "☐",
                (false, true) => "◉",
                (false, false) => "○",
            };
            format!("{mark} {}", choice.label)
        };
        let description = choice.description.as_deref().map(|description| {
            div()
                .text_size(px(12.))
                .text_color(rgb(if lit { GROUND } else { DIM }))
                .child(writer.plain(description, "\n"))
        });
        let id = format!("question-{index}-{at}-option-{}", option + 1);
        div()
            .id(SharedString::from(id.clone()))
            .debug_selector(move || id)
            .flex()
            .flex_col()
            .gap(px(2.))
            .px(px(10.))
            .py(px(7.))
            .rounded(px(10.))
            .text_size(px(13.))
            .cursor_pointer()
            .map(|button| {
                if lit {
                    button
                        .bg(rgb(ASKING))
                        .border_1()
                        .border_color(rgba(PRIMARY_EDGE))
                        .shadow(depth::shadows(CONTROL))
                        .text_color(rgb(GROUND))
                        .font_weight(FontWeight::SEMIBOLD)
                } else {
                    button
                        .bg(rgb(ASKING_BUTTON))
                        .stand(CONTROL)
                        .text_color(rgb(FOREGROUND))
                        .hover(|style| style.bg(rgb(ASKING_EDGE)))
                }
            })
            .child(SharedString::from(label))
            .children(description)
            .on_hint_click(cx.listener(move |view, _, _, cx| view.pick(index, at, option, cx)))
    });
    let other = question.other.then(|| {
        let label = match &picked.other {
            Some(words) => format!("✎ {words}"),
            None if question.options.is_empty() => "✎ Write your answer…".to_owned(),
            None => "✎ Other…".to_owned(),
        };
        let id = format!("question-{index}-{at}-other");
        div()
            .id(SharedString::from(id.clone()))
            .debug_selector(move || id)
            .px(px(10.))
            .py(px(7.))
            .rounded(px(10.))
            .text_size(px(13.))
            .cursor_text()
            .sink(false)
            .text_color(rgb(if picked.other.is_some() {
                FOREGROUND
            } else {
                DIM
            }))
            .hover(|style| style.bg(rgb(ASKING_BUTTON)))
            .child(SharedString::from(label))
            .on_hint_click(cx.listener(move |view, _, window, cx| {
                view.open_other(index, at, window, cx);
            }))
    });
    div()
        .flex()
        .flex_col()
        .gap(px(6.))
        .children(header)
        .children(text)
        .children(options)
        .children(other)
        .into_any_element()
}

/// A picture shown in the conversation, as big as fits, or a video, on
/// a line of its own, each with its caption, or where it was shown from,
/// under it: a click opens it on the stage, where a video plays.
/// How wide a picture of `size` is drawn, as big as fits in
/// `MEDIA_WIDTH` by `MEDIA_HEIGHT`, keeping its shape, so that its height
/// follows from its width with no empty band beside it; one of no known size
/// takes the whole width.
fn media_width(size: Option<(u32, u32)>) -> f32 {
    size.map_or(MEDIA_WIDTH, |size| {
        fitted(size, (MEDIA_WIDTH, MEDIA_HEIGHT))
    })
}

/// How wide a picture of `size`, in pixels, is drawn to fit in `within`,
/// across and down, keeping its shape, and no bigger than it is; one of
/// no size takes the whole width.
#[expect(
    clippy::cast_precision_loss,
    reason = "a picture is far smaller than f32 counts exactly"
)]
fn fitted((width, height): (u32, u32), (across, down): (f32, f32)) -> f32 {
    if width == 0 || height == 0 {
        return across;
    }
    let (width, height) = (width as f32, height as f32);
    width.min(down * width / height).min(across)
}

fn render_media(
    index: usize,
    (file, kind, from, caption): (&str, MediaKind, &str, Option<&str>),
    size: Option<(u32, u32)>,
    cx: &mut Context<ChatView>,
) -> AnyElement {
    let link = format!("cox://api/media/{file}");
    let shown = match (kind, coxd::media::kept(file)) {
        (MediaKind::Image, Some((path, _))) => div()
            .max_w_full()
            .child(
                gpui::img(path)
                    .w(px(media_width(size)))
                    .max_w_full()
                    .object_fit(gpui::ObjectFit::Contain)
                    .rounded(px(8.)),
            )
            .into_any_element(),
        _ => div()
            .flex()
            .items_center()
            .gap_2()
            .px(px(12.))
            .py(px(10.))
            .rounded(px(8.))
            .bg(rgb(RAISED))
            .text_color(rgb(LINK))
            .child("▶")
            .child(
                div()
                    .min_w_0()
                    .child(ellipsis(SharedString::from(from.to_owned()))),
            )
            .into_any_element(),
    };
    let under = caption.unwrap_or(from).to_owned();
    div()
        .id(("media", index))
        .debug_selector(move || format!("media-{index}"))
        .flex()
        .flex_col()
        .gap_1()
        .cursor_pointer()
        .child(shown)
        .child(
            div()
                .text_size(px(12.))
                .text_color(rgb(DIM))
                .child(SharedString::from(under)),
        )
        .on_hint_click(cx.listener(move |view, _, window, cx| view.show_link(&link, window, cx)))
        .into_any_element()
}

/// How big a picture or video shown is drawn on the card the human closes
/// the work on, square.
const THUMBNAIL: f32 = 80.;

/// The picture or video `file` the agent showed, at `index`, small and
/// square, for the card the human closes the work on: a click opens it
/// on the stage, as the picture in the conversation does.
/// The row of the closing card that says how many files changed where
/// the chat works, which a click shows on the stage's "Changes".
fn render_changed(changed: usize, cx: &mut Context<ChatView>) -> AnyElement {
    let said = match changed {
        0 => "No file changed".to_owned(),
        1 => "1 file changed".to_owned(),
        many => format!("{many} files changed"),
    };
    div()
        .id("closing-changes")
        .debug_selector(|| "closing-changes".to_owned())
        .flex()
        .items_center()
        .gap_2()
        .px_3()
        .py(px(6.))
        .rounded(px(8.))
        .border_1()
        .border_color(rgb(BORDER))
        .bg(rgb(RAISED))
        .cursor_pointer()
        .hover(|row| row.bg(rgb(HOVER)))
        .child(div().flex_1().child(said))
        .child(div().text_color(rgb(DIM)).child("Changes ›"))
        .on_hint_click(cx.listener(|view, _, window, cx| {
            if let Some(stage) = view.stage() {
                stage.update(cx, |stage, cx| stage.show_folder_changes(window, cx));
            }
        }))
        .into_any_element()
}

/// What the agent showed of the work at `index`, `entry`, as a tile of the
/// card the human closes the work on: a picture, a video, a file, or a
/// page shown at a place (see [`PageShown`]).
fn render_tile(index: usize, entry: &Entry, cx: &mut Context<ChatView>) -> Option<AnyElement> {
    match entry {
        Entry::Media {
            file, kind, from, ..
        } => Some(render_thumbnail(index, file, *kind, from, cx)),
        Entry::Shown {
            path,
            markdown,
            lines,
            ..
        } => Some(render_shown_tile(index, path, *markdown, *lines, cx)),
        entry => PageShown::of(entry).map(|shown| render_page_tile(index, shown, cx)),
    }
}

/// Where the file the agent showed at `path` opens, at `lines`: as
/// Markdown, or as code at the lines, as a path in the conversation does.
fn shown_link(path: &str, lines: Option<(usize, usize)>) -> String {
    match lines {
        Some((first, last)) if first == last => format!("{path}:{first}"),
        Some((first, last)) => format!("{path}:{first}-{last}"),
        None => path.to_owned(),
    }
}

/// What a file the agent showed is called, with its lines, if it named
/// them, as `main.rs:12-20`.
fn shown_name(path: &str, lines: Option<(usize, usize)>) -> String {
    let name = std::path::Path::new(path).file_name().map_or_else(
        || path.to_owned(),
        |name| name.to_string_lossy().into_owned(),
    );
    match lines {
        Some((first, last)) if first == last => format!("{name}:{first}"),
        Some((first, last)) => format!("{name}:{first}-{last}"),
        None => name,
    }
}

/// A file the agent showed the human on the stage, as a row of the
/// conversation, which a click opens there again.
fn render_shown(
    index: usize,
    path: &str,
    markdown: bool,
    lines: Option<(usize, usize)>,
    cx: &mut Context<ChatView>,
) -> AnyElement {
    let link = shown_link(path, lines);
    let at = lines.map(|_| shown_name(path, lines));
    div()
        .id(("shown", index))
        .debug_selector(move || format!("shown-{index}"))
        .flex()
        .items_center()
        .gap_2()
        .px(px(12.))
        .py(px(8.))
        .rounded(px(8.))
        .bg(rgb(RAISED))
        .cursor_pointer()
        .hover(|row| row.bg(rgb(HOVER)))
        .child(
            div()
                .text_color(rgb(LINK))
                .child(if markdown { "≡" } else { "‹›" }),
        )
        .child(
            div()
                .flex_1()
                .min_w_0()
                .child(ellipsis(SharedString::from(path.to_owned()))),
        )
        .children(at.map(|at| {
            div()
                .text_size(px(12.))
                .text_color(rgb(DIM))
                .child(SharedString::from(at))
        }))
        .on_hint_click(cx.listener(move |view, _, window, cx| view.show_link(&link, window, cx)))
        .into_any_element()
}

/// A file the agent showed, as a tile of the card the human closes the
/// work on, beside the pictures, which a click opens on the stage.
fn render_shown_tile(
    index: usize,
    path: &str,
    markdown: bool,
    lines: Option<(usize, usize)>,
    cx: &mut Context<ChatView>,
) -> AnyElement {
    let link = shown_link(path, lines);
    let name = shown_name(path, lines);
    div()
        .id(("shown-tile", index))
        .debug_selector(move || format!("shown-tile-{index}"))
        .size(px(THUMBNAIL))
        .flex()
        .flex_col()
        .items_center()
        .justify_center()
        .gap_1()
        .p_1()
        .rounded(px(8.))
        .overflow_hidden()
        .bg(rgb(RAISED))
        .cursor_pointer()
        .child(
            div()
                .text_size(px(18.))
                .text_color(rgb(LINK))
                .child(if markdown { "≡" } else { "‹›" }),
        )
        .child(
            div()
                .w_full()
                .text_size(px(11.))
                .text_color(rgb(DIM))
                .text_center()
                .child(ellipsis(SharedString::from(name))),
        )
        .tooltip(crate::ui::tip(path.to_owned()))
        .on_hint_click(cx.listener(move |view, _, window, cx| view.show_link(&link, window, cx)))
        .into_any_element()
}

/// What a map the agent showed is called: the map, by its name, unless
/// the project's first, and the node it opened at last, by its id.
fn map_shown_name(map: Option<&str>, at: &[String]) -> (String, Option<String>) {
    let name = map.map_or_else(|| "Map".to_owned(), |map| format!("Map {map}"));
    (name, at.last().cloned())
}

/// A page of the stage the agent showed the human at a place, as the
/// conversation draws it: a map, a trace or a contract.
struct PageShown {
    /// What its row and its tile go by, as `map-shown` and `map-tile`.
    row: &'static str,
    tile: &'static str,
    icon: crate::ui::icons::Icon,
    name: String,
    /// Where on it the agent opened it, if anywhere.
    at: Option<String>,
    /// The address that opens it there again.
    link: String,
}

impl PageShown {
    /// What `entry` keeps of a page the agent showed, if it is of one:
    /// the one place that says what each such page goes by.
    fn of(entry: &Entry) -> Option<Self> {
        use crate::stage::links;
        use crate::ui::icons::Icon;
        Some(match entry {
            Entry::MapShown { map, at } => {
                let (name, at_last) = map_shown_name(map.as_deref(), at);
                Self {
                    row: "map-shown",
                    tile: "map-tile",
                    icon: Icon::Map,
                    name,
                    at: at_last,
                    link: links::map_url(map.as_deref(), at),
                }
            }
            Entry::TraceShown { trace, step } => Self {
                row: "trace-shown",
                tile: "trace-tile",
                icon: Icon::Trace,
                name: format!("Trace {trace}"),
                at: step.map(|step| format!("step {step}")),
                link: links::trace_url(trace, *step),
            },
            Entry::ContractShown { contract, at } => Self {
                row: "contract-shown",
                tile: "contract-tile",
                icon: Icon::Contract,
                name: format!("Contract {contract}"),
                at: at.clone(),
                link: links::contract_url(contract, at.as_deref()),
            },
            _ => return None,
        })
    }
}

/// A page the agent showed on the stage, as a row, which a click opens
/// there again, where the agent opened it.
fn render_page_shown(index: usize, shown: PageShown, cx: &mut Context<ChatView>) -> AnyElement {
    let PageShown {
        row,
        icon,
        name,
        at,
        link,
        ..
    } = shown;
    div()
        .id((row, index))
        .debug_selector(move || format!("{row}-{index}"))
        .flex()
        .items_center()
        .gap_2()
        .px(px(12.))
        .py(px(8.))
        .rounded(px(8.))
        .bg(rgb(RAISED))
        .cursor_pointer()
        .hover(|row| row.bg(rgb(HOVER)))
        .child(crate::ui::icons::icon(icon, 14., LINK))
        .child(div().flex_none().child(SharedString::from(name)))
        .child(
            div()
                .flex_1()
                .min_w_0()
                .text_size(px(12.))
                .text_color(rgb(DIM))
                .children(at.map(|at| ellipsis(SharedString::from(at)))),
        )
        .on_hint_click(cx.listener(move |view, _, window, cx| view.show_link(&link, window, cx)))
        .into_any_element()
}

/// A page the agent showed, as a tile of the card the human closes the
/// work on, beside the pictures, which a click opens on the stage.
fn render_page_tile(index: usize, shown: PageShown, cx: &mut Context<ChatView>) -> AnyElement {
    let PageShown {
        tile,
        icon,
        name,
        at,
        link,
        ..
    } = shown;
    let tip = at
        .as_ref()
        .map_or_else(|| name.clone(), |at| format!("{name}: {at}"));
    div()
        .id((tile, index))
        .debug_selector(move || format!("{tile}-{index}"))
        .size(px(THUMBNAIL))
        .flex()
        .flex_col()
        .items_center()
        .justify_center()
        .gap_1()
        .p_1()
        .rounded(px(8.))
        .overflow_hidden()
        .bg(rgb(RAISED))
        .cursor_pointer()
        .child(crate::ui::icons::icon(icon, 18., LINK))
        .child(
            div()
                .w_full()
                .text_size(px(11.))
                .text_color(rgb(DIM))
                .text_center()
                .child(ellipsis(SharedString::from(at.unwrap_or(name)))),
        )
        .tooltip(crate::ui::tip(tip))
        .on_hint_click(cx.listener(move |view, _, window, cx| view.show_link(&link, window, cx)))
        .into_any_element()
}

fn render_thumbnail(
    index: usize,
    file: &str,
    kind: MediaKind,
    from: &str,
    cx: &mut Context<ChatView>,
) -> AnyElement {
    let link = format!("cox://api/media/{file}");
    let shown = match (kind, coxd::media::kept(file)) {
        (MediaKind::Image, Some((path, _))) => gpui::img(path)
            .size(px(THUMBNAIL))
            .object_fit(gpui::ObjectFit::Cover)
            .into_any_element(),
        _ => div().text_color(rgb(LINK)).child("▶").into_any_element(),
    };
    div()
        .id(("thumbnail", index))
        .debug_selector(move || format!("thumbnail-{index}"))
        .size(px(THUMBNAIL))
        .flex()
        .items_center()
        .justify_center()
        .rounded(px(8.))
        .overflow_hidden()
        .bg(rgb(RAISED))
        .cursor_pointer()
        .child(shown)
        .tooltip(crate::ui::tip(from.to_owned()))
        .on_hint_click(cx.listener(move |view, _, window, cx| view.show_link(&link, window, cx)))
        .into_any_element()
}

/// What the triggers that run as the agent asks the human's permission
/// gathered for the human to answer with, each by its name, with a mark of
/// how it went, and what it said: its headline first, which the human
/// reads first, as on the phone. One that gathers yet says so, dimmer.
fn render_gathered(index: usize, gathered: &[Check], writer: &mut Writer) -> Option<AnyElement> {
    if gathered.is_empty() {
        return None;
    }
    let each = gathered.iter().map(|check| {
        let (dot, filled) = match check.state {
            CheckState::Waiting => (DISABLED, false),
            CheckState::Running => (LINK, false),
            CheckState::Passed => (ACCENT, true),
            CheckState::Failed => (ASKING, true),
            CheckState::Broken => (FAILED_MARK, true),
        };
        let name = div()
            .flex()
            .items_center()
            .gap(px(6.))
            .text_size(px(12.))
            .font_family(CODE_FONT)
            .text_color(rgb(DIM))
            .child(
                div()
                    .flex_shrink_0()
                    .size(px(7.))
                    .rounded_full()
                    .border_1()
                    .border_color(rgb(dot))
                    .when(filled, |mark| mark.bg(rgb(dot))),
            )
            .child(SharedString::from(check.name.clone()));
        let said = match (check.state, check.said.as_deref()) {
            (CheckState::Running, _) => div()
                .text_size(px(13.))
                .text_color(rgb(FAINT))
                .child("Gathering what you need to answer…"),
            (_, Some(said)) => {
                let headline = conversation::headline(said).unwrap_or_default();
                let rest = said
                    .trim()
                    .split_once('\n')
                    .map_or("", |(_, rest)| rest.trim());
                div()
                    .flex()
                    .flex_col()
                    .gap_1()
                    .text_size(px(13.))
                    .child(
                        div()
                            .font_weight(gpui::FontWeight::SEMIBOLD)
                            .child(writer.plain(headline, "\n")),
                    )
                    .when(!rest.is_empty(), |said| {
                        said.child(div().text_color(rgb(DIM)).child(writer.markdown(rest)))
                    })
            }
            (_, None) => div()
                .text_size(px(13.))
                .text_color(rgb(FAINT))
                .child("It said nothing."),
        };
        div().flex().flex_col().gap_1().child(name).child(said)
    });
    Some(
        div()
            .debug_selector(move || format!("gathered-{index}"))
            .flex()
            .flex_col()
            .gap(px(10.))
            .children(each)
            .into_any_element(),
    )
}

/// The line of a tool call or a permission request: whether what it
/// shows is open, if it shows something, its mark, in its color, and its
/// title, as Markdown.
fn line_of(
    index: usize,
    open: Option<bool>,
    (mark, color): (&'static str, u32),
    title: &str,
    writer: &mut Writer,
) -> Stateful<gpui::Div> {
    div()
        .id(("line", index))
        .debug_selector(move || format!("line-{index}"))
        .flex()
        .gap_2()
        .child(disclosure(open))
        .child(div().flex_shrink_0().text_color(rgb(color)).child(mark))
        .child(
            div()
                .flex_1()
                .min_w_0()
                .text_color(rgb(DIM))
                .child(writer.markdown(title)),
        )
}

/// A small "flow" at the end of the line of the tool call `id`, which
/// opens the flow of the call through Cox on the stage (see
/// [`crate::stage::flow`]).
fn flow_button(index: usize, id: &str, cx: &mut Context<ChatView>) -> impl IntoElement {
    let link = crate::stage::flow::link(id);
    div()
        .id(("flow", index))
        .debug_selector(move || format!("flow-{index}"))
        .flex_shrink_0()
        .px_1()
        .rounded_sm()
        .text_xs()
        .text_color(rgb(DIM))
        .cursor_pointer()
        .hover(|style| style.bg(rgb(BUTTON_HOVER)).text_color(rgb(LINK)))
        .child("flow")
        .on_hint_click(cx.listener(move |view, _, window, cx| {
            // Not a click on the line, which opens what the call shows.
            cx.stop_propagation();
            view.show_link(&link, window, cx);
        }))
}

/// `line`, for a click to open or close `fold`, if there is something to
/// open.
fn folding(
    line: Stateful<gpui::Div>,
    fold: Option<Fold>,
    cx: &mut Context<ChatView>,
) -> Stateful<gpui::Div> {
    let Some(fold) = fold else {
        return line;
    };
    line.cursor_pointer()
        .hover(|style| style.bg(rgb(BUTTON)))
        .on_hint_click(cx.listener(move |view, _, _, cx| {
            view.folds.flip(fold);
            cx.notify();
        }))
}

/// The title of a tool call, short, as its chip shows it: as text, not
/// Markdown, and each path by its last part, as `Read src/main.rs` is
/// `Read main.rs`. A word with more than a path in it, as a command's
/// `PATH="$HOME/.cargo/bin:$PATH"`, stays whole, since its last part
/// alone would read as something else.
fn short(title: &str) -> String {
    title
        .split_whitespace()
        .map(|word| {
            let word = word.trim_matches('`');
            let path = word
                .chars()
                .all(|c| c.is_alphanumeric() || "/._-~@+".contains(c));
            match word.rsplit_once('/') {
                Some((_, last)) if path && !last.is_empty() => last,
                _ => word,
            }
        })
        .collect::<Vec<_>>()
        .join(" ")
}

/// What the chip of a tool call titled `title` shows: for a `command`,
/// what the agent said it is for, `about`, or else the command's gist
/// (see [`commands::called`]), short; for another call, its title,
/// short. With whether it shows what the agent said, as prose.
fn step_title(title: &str, command: bool, about: Option<&str>) -> (String, bool) {
    match about {
        Some(about) if command => (about.to_owned(), true),
        _ if command => (short(&commands::called(title, None)), false),
        _ => (short(title), false),
    }
}

/// `count` of what `one` names, as "1 thought" or "3 thoughts".
fn counted(count: usize, one: &str) -> String {
    if count == 1 {
        format!("1 {one}")
    } else {
        format!("{count} {one}s")
    }
}

/// The steps of a plan, each under a mark of how far it has gone.
pub(super) fn render_steps(steps: &[Step]) -> gpui::Div {
    div().flex().flex_col().children(steps.iter().map(|step| {
        let (mark, color, text) = match step.state {
            StepState::Completed => ("✓", ACCENT, DIM),
            StepState::InProgress => ("●", LINK, FOREGROUND),
            StepState::Pending => ("○", DIM, FOREGROUND),
        };
        div()
            .flex()
            .gap_2()
            .child(div().flex_shrink_0().text_color(rgb(color)).child(mark))
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .text_color(rgb(text))
                    .child(SharedString::from(step.text.clone())),
            )
    }))
}

/// The mark of whether a part is open, `None` for one with nothing to
/// open, which keeps the place of the mark.
pub(super) fn disclosure(open: Option<bool>) -> gpui::Div {
    let mark = match open {
        Some(true) => "▾",
        Some(false) => "▸",
        None => "",
    };
    div()
        .flex_shrink_0()
        .w(px(12.))
        .text_color(rgb(DIM))
        .child(mark)
}

/// What a tool call or a permission request shows, under its title, or
/// `None` when it shows nothing: text as Markdown, as the agent sends
/// what a command printed in a code block. It scrolls on its own once it
/// is tall, such as a long output or a change to a large file.
fn render_content(
    index: usize,
    content: &[Content],
    writer: &mut Writer,
) -> Option<gpui::AnyElement> {
    if content.is_empty() {
        return None;
    }
    let shown: Vec<_> = content
        .iter()
        .map(|content| match content {
            Content::Text(text) => writer.markdown(text),
            Content::Diff { path, lines } => render_diff(path, lines, writer),
        })
        .collect();
    let content = div()
        .id(("content", index))
        .debug_selector(move || format!("content-{index}"))
        .max_h(px(CONTENT_HEIGHT))
        .overflow_y_scroll()
        .flex()
        .flex_col()
        .gap_1()
        .pl_2()
        .border_l_1()
        .border_color(rgb(BORDER))
        .text_size(px(12.))
        .children(shown);
    Some(content.into_any_element())
}

/// A change to the file at `path`, as the Changes tab draws one: a card
/// headed by the path and the lines it gains and loses, over its lines.
fn render_diff(path: &str, lines: &[Line], writer: &mut Writer) -> gpui::Div {
    let added = lines
        .iter()
        .filter(|line| matches!(line, Line::Added(_)))
        .count();
    let removed = lines
        .iter()
        .filter(|line| matches!(line, Line::Removed(_)))
        .count();
    div()
        .flex()
        .flex_col()
        .border_1()
        .border_color(rgb(BORDER))
        .rounded(px(8.))
        .overflow_hidden()
        .font_family(CODE_FONT)
        .child(
            div()
                .flex()
                .items_center()
                .gap_3()
                .px_2()
                .py_1()
                .bg(rgb(RAISED))
                .border_b_1()
                .border_color(rgb(BORDER))
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .text_color(rgb(DIM))
                        .child(writer.plain(path, "\n")),
                )
                .child(crate::stage::changes::counts(added, removed)),
        )
        .children(lines.iter().map(|line| render_line(line, writer)))
}

/// One line of a change, on the ground of what the change did to it, its
/// mark in a column of its own, so that a line too long for the
/// conversation wraps clear of it, and copies without it.
fn render_line(line: &Line, writer: &mut Writer) -> gpui::Div {
    let (mark, ground, sign, text) = match line {
        Line::Same(text) => (None, None, "", text.clone()),
        Line::Removed(text) => (
            Some((FAILED_MARK, FAILED)),
            Some(REMOVED_GROUND),
            "−",
            text.clone(),
        ),
        Line::Added(text) => (
            Some((ACCENT, ACCENT)),
            Some(ADDED_GROUND),
            "+",
            text.clone(),
        ),
        Line::Skipped(1) => (None, None, "", "⋯ 1 line".to_owned()),
        Line::Skipped(count) => (None, None, "", format!("⋯ {count} lines")),
    };
    let skipped = matches!(line, Line::Skipped(_));
    div()
        .flex()
        .when_some(ground, |row, ground| row.bg(rgb(ground)))
        .child(
            div()
                .flex_shrink_0()
                .w(px(2.))
                .when_some(mark, |bar, (mark, _)| bar.bg(rgb(mark))),
        )
        .child(
            div()
                .flex_shrink_0()
                .w(px(18.))
                .flex()
                .justify_center()
                .when_some(mark, |sign, (_, color)| sign.text_color(rgb(color)))
                .child(sign),
        )
        .child(
            div()
                .flex_1()
                .min_w_0()
                .pr_2()
                .text_color(rgb(if skipped { DIM } else { FOREGROUND }))
                .child(writer.plain(&text, "\n")),
        )
}

/// How big the tile of a picture the human hands the chat is over the
/// input, each way.
pub(super) const TILE: f32 = 56.;

/// The most a picture the human handed takes of the conversation, across
/// and down.
const HANDED_WIDTH: f32 = 240.;
const HANDED_HEIGHT: f32 = 160.;

/// Where what the human handed is drawn.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Where {
    /// Over the input: a picture as a square tile.
    Composer,
    /// In the conversation: a picture as big as it is, as far as fits.
    Conversation,
}

/// What the human handed the chat, drawn, named `id`: its picture, when
/// it has one, with its name where the mouse rests, or else its chip.
pub(super) fn handed_shown(
    id: gpui::ElementId,
    attachment: &Attachment,
    at: Where,
) -> Stateful<gpui::Div> {
    let kept = attachment
        .picture
        .as_ref()
        .and_then(|picture| Some((picture, coxd::media::block_of(picture)?.0)));
    let Some((picture, path)) = kept else {
        return attachment_chip(id, attachment);
    };
    let shown = match at {
        // A box of the tile's size around the picture, which cuts off
        // what of it is past the square: the picture alone takes the
        // width its shape gives it.
        Where::Composer => div()
            .size(px(TILE))
            .flex_none()
            .rounded(px(8.))
            .overflow_hidden()
            .child(
                gpui::img(path)
                    .size(px(TILE))
                    .object_fit(gpui::ObjectFit::Cover),
            ),
        Where::Conversation => div().max_w_full().child(
            gpui::img(path)
                .w(px(fitted(picture.size(), (HANDED_WIDTH, HANDED_HEIGHT))))
                .max_w_full()
                .object_fit(gpui::ObjectFit::Contain)
                .rounded(px(8.)),
        ),
    };
    let said: String = attachment
        .text
        .lines()
        .take(12)
        .collect::<Vec<_>>()
        .join("\n");
    let tip = if said.is_empty() {
        attachment.label.clone()
    } else {
        format!("{}\n\n{said}", attachment.label)
    };
    div()
        .id(id)
        .flex()
        .flex_none()
        .items_start()
        .gap(px(2.))
        .max_w_full()
        .cursor_pointer()
        .tooltip(crate::ui::tip(tip))
        .child(shown)
}

/// Where a click on what the human handed opens it: its picture, on the
/// stage, when it has one, or else where it is from, when that opens.
pub(super) fn link_of(attachment: &Attachment) -> Option<String> {
    match &attachment.picture {
        Some(picture) => Some(picture.link()),
        None => opens(&attachment.uri).then(|| attachment.uri.clone()),
    }
}

/// A chip of what the human handed the chat, named `id`: where it is
/// from, and, where the mouse rests, the start of what it says.
fn attachment_chip(id: gpui::ElementId, attachment: &Attachment) -> Stateful<gpui::Div> {
    let shown: String = attachment
        .text
        .lines()
        .take(12)
        .collect::<Vec<_>>()
        .join("\n");
    let uri = attachment.uri.clone();
    div()
        .id(id)
        .h(px(24.))
        .max_w(px(260.))
        .pl(px(9.))
        .pr(px(5.))
        .flex()
        .items_center()
        .gap(px(4.))
        .rounded(px(12.))
        .bg(rgb(BUTTON))
        .text_size(px(12.))
        .text_color(rgb(FAINT))
        .when(opens(&uri), |chip| {
            chip.cursor_pointer()
                .hover(|style| style.text_color(rgb(FOREGROUND)))
        })
        .tooltip(crate::ui::tip(format!("{}\n\n{shown}", attachment.uri)))
        .child(
            div()
                .min_w_0()
                .overflow_hidden()
                .whitespace_nowrap()
                .text_ellipsis()
                .child(attachment.label.clone()),
        )
}

/// Whether a click on a chip of what the human handed opens where it is
/// from: a file or a page does, a plugin's too, and the conversation, a
/// terminal, the settings or a region of the window, which no address
/// shows, do not.
fn opens(uri: &str) -> bool {
    ![
        "cox://chat/",
        "cox://terminal",
        "cox://settings",
        "cox://region",
    ]
    .iter()
    .any(|shown| uri.starts_with(shown))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn call(id: &str) -> Entry {
        Entry::ToolCall {
            id: id.to_owned(),
            title: "ls".to_owned(),
            command: false,
            about: None,
            content: Vec::new(),
            result: None,
        }
    }

    #[test]
    fn folds_tool_calls_in_a_row() {
        let entries = [
            Entry::Human("look".to_owned()),
            call("call-1"),
            Entry::Reply("one".to_owned()),
            call("call-2"),
            call("call-3"),
            call("call-4"),
            Entry::Reply("three".to_owned()),
            call("call-5"),
            call("call-6"),
        ];

        assert_eq!(
            shown(&entries, false),
            [
                Shown::Entry(0),
                Shown::Work(1..2),
                Shown::Entry(2),
                Shown::Work(3..6),
                Shown::Entry(6),
                Shown::Work(7..9),
            ]
        );
    }

    #[test]
    fn folds_the_wakes_in_a_row_that_found_nothing_into_one_place() {
        let wake = || {
            Entry::Wake(conversation::Wake {
                at: 0,
                by: conversation::WokenBy::Schedule {
                    name: "hourly".to_owned(),
                },
                line: "Look.".to_owned(),
            })
        };
        let nothing = || Entry::Reply(format!("Checked.\n\n{}", conversation::QUIET));
        let entries = [
            Entry::Human("look".to_owned()),
            Entry::Reply("Here.".to_owned()),
            wake(),
            nothing(),
            wake(),
            call("call-1"),
            nothing(),
            wake(),
            Entry::Reply("CI failed on #540.".to_owned()),
            wake(),
            nothing(),
        ];

        assert_eq!(
            shown(&entries, false),
            [
                Shown::Entry(0),
                Shown::Entry(1),
                Shown::Quiet(2..7),
                Shown::Entry(7),
                Shown::Entry(8),
                Shown::Quiet(9..11),
            ]
        );
        // The turn that runs shows as it arrives.
        assert_eq!(
            shown(&entries, true)[5..],
            [Shown::Entry(9), Shown::Entry(10)]
        );
    }

    #[test]
    fn folds_thoughts_and_plans_with_the_tool_calls() {
        let entries = [
            Entry::Human("look".to_owned()),
            Entry::Thought("Look where?".to_owned()),
            Entry::Reply("Here.".to_owned()),
            Entry::Plan(Vec::new()),
            call("call-1"),
            Entry::Thought("Found it.".to_owned()),
            Entry::Reply("Done.".to_owned()),
        ];

        assert_eq!(
            shown(&entries, false),
            [
                Shown::Entry(0),
                Shown::Entry(1),
                Shown::Entry(2),
                Shown::Work(3..6),
                Shown::Entry(6),
            ]
        );
    }

    #[test]
    fn a_change_of_the_plan_that_drifts_shows_on_the_drifts_card_alone() {
        let revision = |added: &str| {
            cox_core::entry::Revision::between(
                &[],
                &[cox_core::entry::Step {
                    text: added.to_owned(),
                    state: StepState::Pending,
                    since: None,
                    started: None,
                    id: None,
                }],
                &[None],
            )
        };
        let entries = [
            Entry::Human("fix it".to_owned()),
            Entry::Reply("reading".to_owned()),
            Entry::PlanRevised(revision("Lint")),
            Entry::PlanChanged {
                added: vec!["Lint".to_owned()],
                removed: Vec::new(),
            },
            Entry::Reply("linting".to_owned()),
            Entry::PlanRevised(revision("Push")),
            Entry::Reply("pushing".to_owned()),
        ];

        assert_eq!(
            shown(&entries, false),
            [
                Shown::Entry(0),
                Shown::Entry(1),
                Shown::Entry(3),
                Shown::Entry(4),
                Shown::Entry(5),
                Shown::Entry(6),
            ]
        );
        assert_eq!(drift_revision(&entries, 3), Some(&revision("Lint")));
        // A receipt with no drift after it shows on its own line.
        assert_eq!(drift_revision(&entries, 6), None);
        assert_eq!(drift_revision(&entries, 4), None);
    }

    fn shown_media(file: &str) -> Entry {
        Entry::Media {
            file: file.to_owned(),
            kind: MediaKind::Image,
            from: "shot.png".to_owned(),
            caption: None,
            size: None,
        }
    }

    fn passed(name: &str) -> Check {
        Check {
            name: name.to_owned(),
            state: CheckState::Passed,
            said: None,
        }
    }

    #[test]
    fn closes_the_work_of_the_last_line_on_what_it_showed_decided_and_checked() {
        let added = vec!["Fall back to there".to_owned()];
        let entries = [
            Entry::Human("first".to_owned()),
            shown_media("old"),
            Entry::Human("fix the greeting".to_owned()),
            call("call-1"),
            shown_media("new"),
            Entry::Shown {
                file: "0123.md".to_owned(),
                path: "docs/report.md".to_owned(),
                markdown: true,
                lines: None,
            },
            Entry::MapShown {
                map: None,
                at: vec!["shop".to_owned()],
            },
            Entry::TraceShown {
                trace: "order".to_owned(),
                step: Some(5),
            },
            Entry::ContractShown {
                contract: "order".to_owned(),
                at: Some("retry-after-commit".to_owned()),
            },
            Entry::PlanChanged {
                added: added.clone(),
                removed: Vec::new(),
            },
            Entry::Checks(vec![passed("goal")]),
            Entry::Event {
                on: "goal.met".to_owned(),
                checks: vec![passed("smoke")],
            },
        ];

        let closing = closing(&entries).expect("the work closes");
        assert_eq!(closing.shown, [4, 5, 6, 7, 8]);
        assert_eq!(closing.decided, Some((added.as_slice(), &[][..])));
        assert_eq!(
            closing
                .checks
                .iter()
                .map(|check| check.name.as_str())
                .collect::<Vec<_>>(),
            ["goal", "smoke"]
        );
    }

    #[test]
    fn closes_nothing_before_a_line_or_with_nothing_to_close_on() {
        assert_eq!(closing(&[shown_media("before")]), None);
        assert_eq!(
            closing(&[
                Entry::Human("what is this?".to_owned()),
                Entry::Reply("A greeter.".to_owned()),
                Entry::PlanChanged {
                    added: Vec::new(),
                    removed: Vec::new(),
                },
            ]),
            None
        );
    }

    #[test]
    fn a_step_names_each_path_by_its_last_part() {
        assert_eq!(short("Read src/main.rs"), "Read main.rs");
        assert_eq!(short("`cargo test`"), "cargo test");
        assert_eq!(short("Edit `/home/me/app/src/a.rs`"), "Edit a.rs");
        assert_eq!(short("grep greeting src/"), "grep greeting src/");
        assert_eq!(
            short(r#"PATH="$HOME/.cargo/bin:$PATH" cargo test -p cox"#),
            r#"PATH="$HOME/.cargo/bin:$PATH" cargo test -p cox"#
        );
    }

    #[test]
    fn a_command_s_step_says_what_it_is_for_or_else_its_gist() {
        let line = "cd /work/cox && python3 - <<'EOF'\nimport pathlib\nEOF\n";
        assert_eq!(
            step_title(line, true, Some("Patch the tests")),
            ("Patch the tests".to_owned(), true)
        );
        assert_eq!(
            step_title(line, true, None),
            ("python3 - <<'EOF'…".to_owned(), false)
        );
        assert_eq!(
            step_title("Read src/main.rs", false, Some("ignored")),
            ("Read main.rs".to_owned(), false)
        );
    }

    #[test]
    fn a_fold_opens_and_closes_from_how_it_shows_at_first() {
        let mut folds = Folds::default();
        let fold = Fold::Content(3);
        assert!(!folds.is_open(fold, false));
        assert!(folds.is_open(fold, true));

        folds.flip(fold);
        assert!(folds.is_open(fold, false));
        assert!(!folds.is_open(fold, true));
        assert!(!folds.is_open(Fold::Work(3), false));

        folds.flip(fold);
        assert!(!folds.is_open(fold, false));
    }
}
