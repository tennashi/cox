//! What the human sees when the window does not come to coxd, whatever
//! keeps it from it: coxd refused to run (see
//! [`coxd::daemon::client::Refused`]), does not start or answer, or
//! another window has the chats. It is a small window in place of Cox's
//! own, saying that Cox did not open, and why: one who opened Cox from
//! the Dock, or whose Cox restarted itself, sees nothing else of it.
//!
//! Cox does not go on from there, so it starts no CEF, and GPUI runs
//! alone in this process.

use cox_core::theme::{FAILED, FOREGROUND, GROUND, UI_FONT};
use gpui::{
    App, Application, Bounds, Context, Window, WindowBounds, WindowOptions, div, prelude::*, px,
    rgb, size,
};

use crate::ui::controls::button::{Kind, button};

/// The title of the window, and its heading.
const TITLE: &str = "Cox did not open";

/// Shows that Cox did not open, and `why`, behind the other apps'
/// windows when `behind`, as Cox's own window would open, until the
/// human closes the window or quits it, which ends Cox as having failed.
///
/// # Panics
///
/// When the window does not open.
pub fn show(why: String, behind: bool) {
    Application::new().run(move |cx: &mut App| {
        #[cfg(target_os = "macos")]
        if behind {
            crate::app::no_dock_icon();
        }
        let bounds = Bounds::centered(None, size(px(460.), px(300.)), cx);
        cx.open_window(
            WindowOptions {
                window_bounds: Some(WindowBounds::Windowed(bounds)),
                focus: !behind,
                ..Default::default()
            },
            |window, cx| {
                window.set_window_title(TITLE);
                cx.new(|_| View { why })
            },
        )
        .expect("the window that says why Cox did not open opens");
        cx.on_window_closed(|_| end()).detach();
        if !behind {
            cx.activate(true);
        }
    });
}

/// Ends Cox as having failed. On macOS, GPUI's quit would end it as
/// having succeeded.
fn end() -> ! {
    std::process::exit(1)
}

/// The window's view.
struct View {
    why: String,
}

impl Render for View {
    fn render(&mut self, _window: &mut Window, _cx: &mut Context<Self>) -> impl IntoElement {
        div()
            .size_full()
            .flex()
            .flex_col()
            .gap_4()
            .p_5()
            .pt(px(36.))
            .bg(rgb(GROUND))
            .font_family(UI_FONT)
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap_3()
                    .flex_1()
                    .child(
                        div()
                            .text_size(px(15.))
                            .font_weight(gpui::FontWeight::SEMIBOLD)
                            .text_color(rgb(FOREGROUND))
                            .child(TITLE),
                    )
                    .child(
                        div()
                            .debug_selector(|| "refused-why".to_owned())
                            .text_size(px(13.))
                            .text_color(rgb(FAILED))
                            .child(self.why.clone()),
                    ),
            )
            .child(
                div()
                    .flex()
                    .justify_end()
                    .child(button("refused-quit", "Quit", Kind::Quiet).on_click(|_, _, _| end())),
            )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[gpui::test]
    fn a_cox_that_did_not_open_says_why_and_can_be_quit(cx: &mut gpui::TestAppContext) {
        let (_view, cx) = cx.add_window_view(|_, _| View {
            why: "coxd does not run: a newer Cox kept the chats".to_owned(),
        });
        cx.run_until_parked();
        assert!(cx.debug_bounds("refused-why").is_some());
        assert!(cx.debug_bounds("refused-quit").is_some());
    }
}
