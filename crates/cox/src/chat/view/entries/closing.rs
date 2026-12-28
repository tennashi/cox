//! What the human closes the work on: the card, under the last entry, of
//! what the agent showed, what it decided on its own, and how the checks
//! went.

use cox_core::theme::{BORDER, DIM, HOVER, RAISED};
use coxd::chats::chat::conversation::{Check, CheckState, Entry, State};
use gpui::{AnyElement, Context, div, prelude::*, px, rgb};

use super::cards::{OFFERING_TONE, answer_card, card_head};
use super::checks::check_chip;
use super::label;
use super::plan::drift_steps;
use super::tiles::{PageShown, render_tile};
use crate::chat::view::ChatView;
use crate::vim::hints::Hinted as _;

/// What the human closes the work their last line left the agent on, in
/// one place, as the phone gathers it: what the agent showed, what it
/// decided on its own, against the plan it started with, and how the
/// checks went as its last turn ended.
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
    for (index, entry) in entries.iter().enumerate().skip(from + 1) {
        match entry {
            Entry::Media { .. } | Entry::Shown { .. } => closing.shown.push(index),
            entry if PageShown::of(entry).is_some() => closing.shown.push(index),
            Entry::PlanChanged { added, removed } => {
                closing.decided = Some((added.as_slice(), removed.as_slice()));
            }
            Entry::Checks(checks) => ended = Some(checks),
            _ => {}
        }
    }
    closing.decided = closing
        .decided
        .filter(|(added, removed)| !added.is_empty() || !removed.is_empty());
    if let Some(ended) = ended {
        closing.checks.extend(ended);
    }
    (!closing.shown.is_empty() || closing.decided.is_some() || !closing.checks.is_empty())
        .then_some(closing)
}

impl ChatView {
    /// Whether the chat shows what the human closes the work on: it waits
    /// for them after the work their last line left it, its agent works
    /// in the project, and not in a folder of its own, and the work has
    /// something to close on.
    pub(super) fn closes(&self) -> bool {
        let waits = match self.conversation.state() {
            State::Idle => true,
            State::Closed => self.row.again,
            _ => false,
        };
        waits
            && coxd::daemon::works_in_project(self.row.setup.as_ref())
            && closing(self.conversation.entries()).is_some()
    }

    /// What the human closes the work on, as [`closing`] gathers it, on a
    /// card after the conversation, whose entries number `entries`: what
    /// the agent showed, which a click opens on the stage, what it decided
    /// on its own, and how the checks went.
    pub(super) fn render_closing(&self, entries: usize, cx: &mut Context<Self>) -> AnyElement {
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
}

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
