//! What the chats the agent opened reported: a row for each chat, and what
//! it said under it.

use cox_core::theme::{DIM, FOREGROUND};
use coxd::chats::chat::conversation::{Report, Stands};
use gpui::{AnyElement, Context, FontWeight, div, prelude::*, px, rgb};

use super::INDENT;
use super::folds::{Fold, disclosure};
use crate::chat::view::ChatView;
use crate::ui::text::Writer;
use crate::ui::text::ellipsis::ellipsis;
use crate::vim::hints::Hinted as _;

impl ChatView {
    /// What the chats the agent opened reported, each under a row of its
    /// name and how it stands: what it last said, and how CI ended on its
    /// pull requests. A click on a row closes what is under it and opens
    /// it again. What Cox tells the agent with the reports is the
    /// agent's, and not drawn.
    pub(super) fn render_reports(
        &self,
        index: usize,
        reports: &[Report],
        writer: &mut Writer,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let fold = Fold::Content(index);
        let open = self.folds.is_open(fold, true);
        let rows = reports.iter().enumerate().map(|(at, report)| {
            let row = report_row(disclosure(Some(open)), report)
                .id(("report", index * 1000 + at))
                .debug_selector(move || format!("report-{index}-{at}"))
                .cursor_pointer()
                .on_hint_click(cx.listener(move |view, _, _, cx| {
                    view.folds.flip(fold);
                    cx.notify();
                }));
            let said = if open {
                report_said(report, format!("report-said-{index}-{at}"), writer)
            } else {
                div()
            };
            div().flex().flex_col().gap_1().child(row).child(said)
        });
        div()
            .debug_selector(move || format!("reports-{index}"))
            .flex()
            .flex_col()
            .gap_3()
            .children(rows.collect::<Vec<_>>())
            .into_any_element()
    }
}

/// How a report says its chat stands, after the chat's name.
fn report_stands(stands: &Stands) -> String {
    match stands {
        Stands::Ended => "Reported".to_owned(),
        Stands::Works => "At work".to_owned(),
        Stands::Asks(asking) => format!("Asks · {asking}"),
    }
}

/// The row of `report`, wherever a chat's report is drawn: `mark`, the
/// chat's name, and how it stands.
pub(crate) fn report_row(mark: impl IntoElement, report: &Report) -> gpui::Div {
    div()
        .flex()
        .gap_2()
        .text_size(px(12.))
        .text_color(rgb(DIM))
        .child(mark)
        .child(
            div()
                .flex_shrink_0()
                .max_w_1_2()
                .overflow_hidden()
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(rgb(FOREGROUND))
                .child(ellipsis(report.name.clone())),
        )
        .child(
            div()
                .min_w_0()
                .overflow_hidden()
                .child(ellipsis(report_stands(&report.stands))),
        )
}

/// What `report` holds under its row: what its chat last said, which a
/// test finds by `named`, and how CI ended on its pull requests.
pub(crate) fn report_said(report: &Report, named: String, writer: &mut Writer) -> gpui::Div {
    let said = report
        .said
        .as_deref()
        .map(|said| writer.markdown(said).debug_selector(move || named));
    let ci: Vec<_> = report
        .ci
        .iter()
        .map(|line| {
            div()
                .text_size(px(12.))
                .text_color(rgb(DIM))
                .child(writer.plain(line, "\n\n"))
        })
        .collect();
    div()
        .pl(px(INDENT))
        .flex()
        .flex_col()
        .gap_1()
        .children(said)
        .children(ci)
}
