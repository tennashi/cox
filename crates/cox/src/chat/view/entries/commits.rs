//! The commits the agent made in a turn.

use cox_core::theme::{ACCENT, ASKING, BORDER_STRONG, CODE_FONT, DIM, FAINT, RAISED};
use gpui::{AnyElement, Context, SharedString, div, prelude::*, px, rgb};

use super::label;
use crate::chat::view::ChatView;
use crate::ui::text::ellipsis::ellipsis;
use crate::vim::hints::Hinted as _;

/// The commits the agent made in a turn, at `index`, as chips on a line,
/// each of which a click shows on the stage's "Changes" of the folder the
/// chat worked in, as what the commit changed.
pub(super) fn render_commits(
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
                    .child(crate::stage::files::changes::counts(
                        commit.added,
                        commit.removed,
                    )),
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
