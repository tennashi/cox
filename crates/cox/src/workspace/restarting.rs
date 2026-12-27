//! Restarting Cox from the window (see [`crate::app::restart`]): the button at
//! the foot of the rail, while something waits for a restart, and the
//! command of the line that does the same at any time.

use gpui::{Context, Entity, div, prelude::*, px, rgb};

use super::Workspace;
use crate::app::restart::How;
use crate::ui::icons::{Icon, icon};
use crate::ui::tip;
use crate::vim::hints::Hinted as _;
use crate::vim::line::Line;
use coxd::reading::theme::{ACCENT, ASKING, HOVER};

/// Restarts Cox, the window alone or with coxd, as
/// [`crate::app::restart::how`] says, saying on `line`, the one at the
/// window's foot, when it does not.
pub(super) fn restart(line: &Entity<Line>, cx: &mut Context<Workspace>) {
    if let Err(error) = crate::app::restart::restart(cx) {
        tracing::error!("Cox does not restart: {error:#}");
        line.update(cx, |line, cx| {
            line.say(format!("Cox does not restart: {error}"), cx);
        });
    }
}

/// The button at the foot of the rail that restarts Cox, while
/// something waits for a restart: in the accent when the window alone
/// restarts, in amber when coxd does too.
pub(super) fn render_button(cx: &mut Context<Workspace>) -> Option<impl IntoElement + use<>> {
    let pending = crate::app::restart::pending(cx)?;
    let ink = match pending.how() {
        How::Window => ACCENT,
        How::WithCoxd => ASKING,
    };
    Some(
        div()
            .id("restart")
            .debug_selector(|| "restart".to_owned())
            .flex_shrink_0()
            .size(px(32.))
            .flex()
            .items_center()
            .justify_center()
            .rounded(px(10.))
            .cursor_pointer()
            .hover(|style| style.bg(rgb(HOVER)))
            .tooltip(tip(pending.told()))
            .child(icon(Icon::Restart, 18., ink))
            .on_hint_mouse_down(cx.listener(|workspace, _, _, cx| {
                cx.stop_propagation();
                let line = workspace.vim.line().clone();
                restart(&line, cx);
            })),
    )
}
