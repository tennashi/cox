//! The agent's plan: its steps, how it changed, and how it differs from
//! the one the human left the agent to.

use cox_core::entry::{Revision, StepsDone};
use cox_core::theme::{ACCENT, ASKING, DIM, FAINT, FOREGROUND, LINK};
use coxd::chats::chat::conversation::{Entry, Step, StepState};
use gpui::{AnyElement, Context, SharedString, div, prelude::*, px, rgb};

use super::folds::{Fold, disclosure, folding};
use super::{INDENT, label};
use crate::chat::view::ChatView;
use crate::ui::text::Writer;

impl ChatView {
    /// A receipt of how the plan changed from the one before it, on a
    /// line that tells how many steps came and went and how much of the
    /// plan was done before and after, in amber once less is, opening to
    /// the steps.
    pub(super) fn render_revision(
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
    pub(super) fn render_plan_entry(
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
pub(in crate::chat::view) fn revision_color(revision: &Revision) -> u32 {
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
/// it wrote one, which shows on no line of its own (see
/// [`super::timeline::shown`]): how much of the plan was done before and
/// after, in amber once less is, and what the receipt tells past the steps
/// above, as a step reworded or undone.
pub(super) fn render_drift(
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
pub(super) fn drift_steps(
    added: &[String],
    removed: &[String],
    writer: &mut Writer,
) -> Vec<gpui::Div> {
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

/// The steps of a plan, each under a mark of how far it has gone.
pub(in crate::chat::view) fn render_steps(steps: &[Step]) -> gpui::Div {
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
