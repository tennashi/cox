//! The bar above the code.

use gpui::{Context, IntoElement, div, prelude::*, px, rgb};

use super::Code;
use crate::stage::files::tree;
use crate::ui::text::ellipsis::ellipsis;
use crate::vim::hints::Hinted as _;
use coxd::host::paths::shortened;
use coxd::reading::theme::{BORDER, BUTTON_HOVER, DIM, DISABLED, FAILED, FOREGROUND};

impl Code {
    /// The bar above the code: the button that shows the project's files
    /// while they are folded, back and forward, the file's path, the
    /// branch it is of, if it is of one no checkout has, the lines it is
    /// shown at, and what the tab says of what the human asked,
    /// the server, and the file when it cannot be read.
    pub(super) fn render_bar(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let lines = self.look.marked.map(|lines| {
            if lines.first == lines.last {
                format!("line {}", lines.first)
            } else {
                format!("lines {}–{}", lines.first, lines.last)
            }
        });
        let server = self
            .server
            .as_ref()
            .and_then(|server| server.read(cx).said());
        let button = |id: &'static str, label: &'static str, enabled: bool| {
            div()
                .id(id)
                .debug_selector(move || id.to_owned())
                .flex_shrink_0()
                .px_1()
                .rounded_sm()
                .map(|button| {
                    if enabled {
                        button
                            .cursor_pointer()
                            .text_color(rgb(FOREGROUND))
                            .hover(|style| style.bg(rgb(BUTTON_HOVER)))
                    } else {
                        button.text_color(rgb(DISABLED))
                    }
                })
                .child(label)
        };
        div()
            .flex()
            .items_center()
            .gap_2()
            .px_3()
            .py_1()
            .border_b_1()
            .border_color(rgb(BORDER))
            .text_color(rgb(DIM))
            .when(tree::is_folded(cx), |bar| {
                bar.child(tree::unfold_button("unfold-files"))
            })
            .when(
                self.history.has_back() || self.history.has_forward(),
                |bar| {
                    bar.child(
                        button("code-back", "‹", self.history.has_back())
                            .on_hint_click(cx.listener(|code, _, _, cx| code.go_back(cx))),
                    )
                    .child(
                        button("code-forward", "›", self.history.has_forward())
                            .on_hint_click(cx.listener(|code, _, _, cx| code.go_forward(cx))),
                    )
                },
            )
            .child(
                div()
                    .debug_selector(|| "code-path".to_owned())
                    .flex_1()
                    .min_w_0()
                    .overflow_hidden()
                    .child(ellipsis(shortened(&self.file.path))),
            )
            .children(self.branch.as_ref().map(|on| {
                // Not the file on disk at this path: the branch's, from Git.
                div()
                    .debug_selector(|| "code-branch".to_owned())
                    .flex_shrink_0()
                    .px(px(5.))
                    .rounded(px(4.))
                    .border_1()
                    .border_color(rgb(BORDER))
                    .text_size(px(11.))
                    .child(format!("on {}, read-only", on.branch))
            }))
            .children(lines.map(|lines| div().flex_shrink_0().child(lines)))
            .children(self.notice.as_ref().map(|notice| {
                div()
                    .debug_selector(|| "code-notice".to_owned())
                    .flex_shrink_0()
                    .child(notice.clone())
            }))
            .children(server.map(|server| {
                div()
                    .debug_selector(|| "code-server".to_owned())
                    // A row, so that the line is as wide as the box: in a
                    // block of its own, under a `max_w`, it was laid out
                    // with no room, and showed only "…".
                    .flex()
                    .min_w_0()
                    .max_w(px(240.))
                    .overflow_hidden()
                    .child(ellipsis(server))
            }))
            .children(self.file.unread.as_ref().map(|error| {
                div()
                    .flex_shrink_0()
                    .text_color(rgb(FAILED))
                    .child(format!("cannot read: {error}"))
            }))
    }
}
