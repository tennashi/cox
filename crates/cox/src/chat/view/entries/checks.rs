//! What runs as a turn ends, or as something else happens: a chip for each
//! trigger, with a mark of how it went, and what those that ran for a
//! permission request gathered.

use cox_core::theme::{
    ACCENT, ASKING, BORDER_STRONG, CODE_FONT, DIM, DISABLED, FAILED, FAILED_MARK, FAINT, LINK,
    RAISED,
};
use coxd::chats::chat::conversation::{self, Check, CheckState, Content};
use gpui::{AnyElement, Context, SharedString, Stateful, div, prelude::*, px, rgb};

use super::content::render_content;
use super::folds::Fold;
use super::label;
use crate::chat::view::ChatView;
use crate::ui::text::Writer;
use crate::ui::text::ellipsis::ellipsis;
use crate::vim::hints::Hinted as _;

/// What happened, as the line of what ran on it names it: the event, as
/// a trigger's `on` names it.
pub(super) fn event_label(on: &str) -> &'static str {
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

impl ChatView {
    /// What runs as a turn ends, or as something else happens, on one
    /// line: `TURN END`, or what happened, as `what` names it, then a chip
    /// for each trigger, with a mark of how it went, which a click opens
    /// what it said under, once it ran.
    pub(super) fn render_checks(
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
}

/// A chip of one of what ran as a turn ended, `check`, which a test finds
/// as `selector`: its name, after a ring while it waits or runs, and a
/// dot once it went: passed, found something, or could not run.
pub(super) fn check_chip(selector: String, check: &Check) -> Stateful<gpui::Div> {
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

/// What the triggers that run as the agent asks the human's permission
/// gathered for the human to answer with, each by its name, with a mark of
/// how it went, and what it said: its headline first, which the human
/// reads first, as on the phone. One that gathers yet says so, dimmer.
pub(super) fn render_gathered(
    index: usize,
    gathered: &[Check],
    writer: &mut Writer,
) -> Option<AnyElement> {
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
