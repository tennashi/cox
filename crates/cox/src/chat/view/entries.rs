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
//!
//! What is here draws each place of the conversation, and picks what draws
//! each kind of entry, which has a module of its own.

mod asking;
mod cards;
mod checks;
mod closing;
pub(super) mod command;
mod commits;
pub(super) mod content;
pub(super) mod folds;
pub(super) mod handed;
mod offers;
pub(super) mod plan;
pub(super) mod reports;
#[cfg(test)]
mod tests;
mod tiles;
pub(super) mod timeline;
pub(super) mod work;

use cox_core::theme::{ACCENT, ACCENT_GROUND, DIM, FAILED, FAINT, LINK};
use coxd::chats::chat::conversation::{self, Entry, ToolCallResult};
use coxd::chats::commands::Why;
use gpui::{AnyElement, Context, FontWeight, div, prelude::*, px, rgb};

use crate::chat::view::ChatView;
use crate::ui::markdown;
use crate::ui::text::Writer;
use asking::render_asking;
use checks::event_label;
use commits::render_commits;
use content::render_content;
use folds::{Fold, folding, line_of, line_with};
use offers::{render_keep, render_proposal};
use plan::{drift_revision, render_drift};
use tiles::{PageShown, render_media, render_page_shown, render_shown};
use timeline::{Place, Shown, on_timeline};
use work::flow_button;

/// How far the work of a fold, and the steps of a plan, are moved right,
/// under their line.
pub(super) const INDENT: f32 = 16.;

/// The text of a speaker's name, and of what goes with it.
pub(super) fn label() -> gpui::Div {
    div()
        .text_size(px(11.))
        .font_weight(FontWeight::SEMIBOLD)
        .text_color(rgb(FAINT))
}

impl ChatView {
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
        let (card, other) = self.render_asked_apart(cx)?;
        Some(
            div()
                .flex()
                .flex_col()
                .gap_2()
                .child(card)
                .children(other)
                .into_any_element(),
        )
    }

    /// As [`Self::render_asked`], the card and the input each on its
    /// own: for a place that scrolls the card, to keep the input in
    /// sight.
    pub fn render_asked_apart(
        &mut self,
        cx: &mut Context<Self>,
    ) -> Option<(AnyElement, Option<AnyElement>)> {
        let at = self.conversation.asked_at()?;
        // The card's text takes the place of what a frame before laid out
        // of its entry, rather than piling up while the chat is not shown.
        self.reading.age(self.conversation.entries().len());
        let card = self.render_entry(at, &self.conversation.entries()[at], cx);
        let other = self
            .render_other_input(cx)
            .map(IntoElement::into_any_element);
        Some((card, other))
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
            Entry::Reply(text) => self
                .write_reply(index, &markdown::parse(text), writer, cx)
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
                let command = self.command_at(index);
                let beyond = command.as_ref().map(|command| command.beyond_why(content));
                let content = beyond.as_deref().unwrap_or(content);
                let opens = (!content.is_empty()).then_some(open);
                let line = match &command {
                    // The command shows under it, laid out.
                    Some(command) => {
                        let what = match &command.why {
                            Some(Why::About(about)) => about,
                            _ => "Command",
                        };
                        line_with(index, opens, (mark, color), writer.plain(what, "\n\n"))
                    }
                    None => line_of(index, opens, (mark, color), title, &mut writer),
                };
                let line = line.child(flow_button(index, id, cx));
                let line = folding(line, opens.map(|_| fold), cx);
                div()
                    .flex()
                    .flex_col()
                    .gap_1()
                    .child(line)
                    .children(command.map(|command| {
                        self.render_command(index, &command, false, &mut writer, cx)
                    }))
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
                let command = self.command_at(index);
                let beyond = command.as_ref().map(|command| command.beyond_why(content));
                let content = beyond.as_deref().unwrap_or(content);
                let asked = (title.as_str(), content, gathered.as_slice());
                if self.conversation.asked_at() == Some(index) {
                    let command = command.map(|command| {
                        let why = Self::render_why(index, &command, &mut writer);
                        let laid = self.render_command(index, &command, true, &mut writer, cx);
                        (why, laid)
                    });
                    render_asking(index, asked, command, options, &mut writer, cx)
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
                    self.render_answered(index, asked, command.as_ref(), answer, &mut writer, cx)
                }
            }
        }
    }

    /// The reply at `index`, the `blocks` of its Markdown, its snippets to
    /// run and its diagrams to show larger where the chat has a stage.
    pub(super) fn write_reply(
        &self,
        index: usize,
        blocks: &[markdown::Block],
        writer: Writer,
        cx: &mut Context<Self>,
    ) -> gpui::Div {
        writer
            .running(self.runs(cx))
            .showing(
                self.stage
                    .as_ref()
                    .map(|stage| std::rc::Rc::clone(&stage.diagrams)),
            )
            .blocks(blocks)
            .debug_selector(move || format!("reply-{index}"))
    }
}
