//! Restarting Cox from the window (see [`crate::restart`]): the button at
//! the foot of the rail, while something waits for a restart, and the
//! command of the line that does the same at any time.

use gpui::{Context, div, prelude::*, px, rgb};

use super::Workspace;
use crate::restart::How;
use crate::ui::icons::{Icon, icon};
use crate::ui::tip;
use crate::vim::hints::Hinted as _;
use coxd::theme::{ACCENT, ASKING, HOVER};

impl Workspace {
    /// Restarts Cox, the window alone or with coxd, as
    /// [`crate::restart::how`] says.
    pub(super) fn restart(&self, cx: &mut Context<Self>) {
        if let Err(error) = crate::restart::restart(cx) {
            tracing::error!("Cox does not restart: {error:#}");
            self.line.update(cx, |line, cx| {
                line.say(format!("Cox does not restart: {error}"), cx);
            });
        }
    }

    /// The button at the foot of the rail that restarts Cox, while
    /// something waits for a restart: in the accent when the window alone
    /// restarts, in amber when coxd does too.
    pub(super) fn render_restart_button(
        cx: &mut Context<Self>,
    ) -> Option<impl IntoElement + use<>> {
        let pending = crate::restart::pending(cx)?;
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
                    workspace.restart(cx);
                })),
        )
    }
}
