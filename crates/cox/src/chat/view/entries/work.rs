//! The work the agent does between its replies, folded: its tool calls as
//! chips, and its thoughts; and the wakes that found nothing, folded too.

use std::ops::Range;

use cox_core::entry::StepsDone;
use cox_core::theme::{
    ACCENT, BORDER_STRONG, BUTTON_HOVER, CODE_FONT, DIM, DISABLED, FAILED, FAILED_GROUND,
    FAILED_MARK, FAINT, FOREGROUND, LINK, RAISED, UI_FONT,
};
use coxd::chats::chat::conversation::{self, Entry, State, ToolCallResult};
use gpui::{AnyElement, Context, SharedString, Stateful, div, prelude::*, px, rgb};

use super::folds::{Fold, disclosure};
use super::{INDENT, label};
use crate::chat::view::ChatView;
use crate::stage::plugins::commands;
use crate::ui::text::Writer;
use crate::ui::text::ellipsis::ellipsis;
use crate::vim::hints::Hinted as _;

impl ChatView {
    /// Whether the entry at `index` is still arriving: the last of a turn
    /// that runs.
    fn is_arriving(&self, index: usize) -> bool {
        matches!(self.conversation.state(), State::Busy | State::Stopping)
            && index + 1 == self.conversation.entries().len()
    }

    /// The row of the wakes of `turns` that found nothing, with those
    /// wakes: which schedule woke the thread, when, and how many times. A
    /// click on it opens what is under it, or puts it away.
    pub(in crate::chat::view) fn quiet_row(
        &self,
        turns: Range<usize>,
        cx: &mut Context<Self>,
    ) -> (Stateful<gpui::Div>, Vec<&conversation::Wake>) {
        let start = turns.start;
        let fold = Fold::Quiet(start);
        let open = self.folds.is_open(fold, false);
        let wakes: Vec<&conversation::Wake> = self.conversation.entries()[turns]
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
        (row, wakes)
    }

    /// The wakes of `turns` that found nothing, on one muted row (see
    /// [`Self::quiet_row`]). A click opens what their turns said under
    /// it.
    pub(super) fn render_quiet(&self, turns: Range<usize>, cx: &mut Context<Self>) -> AnyElement {
        let entries = self.conversation.entries();
        let start = turns.start;
        let open = self.folds.is_open(Fold::Quiet(start), false);
        let (row, wakes) = self.quiet_row(turns.clone(), cx);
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

    /// The work the agent did one after another, under a line that names
    /// who did it, `name`, where they start with it, and counts its steps,
    /// the tool calls, and tells how far its plan has gone. Closed, it
    /// shows each call as a chip of how it went, which opens the call's
    /// line under the chips, and the last thought, which shows as it
    /// arrives; open, it shows each entry on its line.
    pub(super) fn render_work(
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
        let fold = Fold::Step(index);
        let open = self.folds.is_open(fold, false);
        self.step_chip(index, RAISED, open)
            .debug_selector(move || format!("step-{index}"))
            .on_hint_click(cx.listener(move |view, _, _, cx| {
                view.folds.flip(fold);
                cx.notify();
            }))
            .into_any_element()
    }

    /// The chip of the tool call at `index`, on `ground` unless it
    /// failed, edged while what it opens is `open`: what is drawn of it,
    /// for whoever shows the call to say what a click on it opens.
    pub(in crate::chat::view) fn step_chip(
        &self,
        index: usize,
        ground: u32,
        open: bool,
    ) -> Stateful<gpui::Div> {
        let Some(Entry::ToolCall {
            title,
            command,
            about,
            result,
            ..
        }) = self.conversation.entries().get(index)
        else {
            return div().id(("step", index));
        };
        let (shown, said) = step_title(title, *command, about.as_deref());
        let font = if said { UI_FONT } else { CODE_FONT };
        let (dot, ground, text) = match result {
            None => (LINK, ground, DIM),
            Some(ToolCallResult::Completed) => (ACCENT, ground, DIM),
            Some(ToolCallResult::Failed) => (FAILED_MARK, FAILED_GROUND, FAILED),
            Some(ToolCallResult::Cancelled) => (DISABLED, ground, FAINT),
        };
        div()
            .id(("step", index))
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
    }

    /// What the agent thought, as an aside: its start, in italics on a
    /// line of its own, which opens to all of it.
    pub(super) fn render_thought(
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
}

/// A small "flow" at the end of the line of the tool call `id`, which
/// opens the flow of the call through Cox on the stage (see
/// [`crate::stage::flow`]).
pub(in crate::chat::view) fn flow_button(
    index: usize,
    id: &str,
    cx: &mut Context<ChatView>,
) -> impl IntoElement {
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

/// The title of a tool call, short, as its chip shows it: as text, not
/// Markdown, and each path by its last part, as `Read src/main.rs` is
/// `Read main.rs`. A word with more than a path in it, as a command's
/// `PATH="$HOME/.cargo/bin:$PATH"`, stays whole, since its last part
/// alone would read as something else.
pub(super) fn short(title: &str) -> String {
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
pub(in crate::chat::view) fn step_title(
    title: &str,
    command: bool,
    about: Option<&str>,
) -> (String, bool) {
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
