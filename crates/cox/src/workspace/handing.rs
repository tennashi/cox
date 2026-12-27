//! What the human hands a chat from elsewhere on the screen (see
//! [`crate::chat::hand`]): which chat takes it, and how it gets there.

use gpui::{App, Context, Entity, Window};

use super::{Chat, Workspace};
use crate::chat::view::ChatView;

/// Gives what the human handed to the chat that takes it (see
/// [`to`]); with no such chat, it goes nowhere.
pub(super) fn take(workspace: &mut Workspace, window: &mut Window, cx: &mut Context<Workspace>) {
    let handed = crate::chat::hand::take(cx);
    if handed.is_empty() {
        return;
    }
    if let Some(view) = to(workspace, window, cx) {
        give(workspace, &view, handed, window, cx);
    }
}

/// The chat that takes what the human hands with a key, which says
/// no chat: the standing thread while its float has the keyboard, or
/// else the chat shown.
pub(super) fn to(workspace: &Workspace, window: &Window, cx: &App) -> Option<Entity<ChatView>> {
    let thread = workspace.float.view();
    thread
        .filter(|_| workspace.float.has_keyboard(window, cx))
        .or_else(|| workspace.roster.shown().and_then(Chat::view))
        .cloned()
}

/// Gives `handed` to the chat `view`, unfolding the panel, unless it
/// is the standing thread's, for the human to see it there.
pub(super) fn give(
    workspace: &mut Workspace,
    view: &Entity<ChatView>,
    handed: Vec<cox_core::entry::Attachment>,
    window: &mut Window,
    cx: &mut Context<Workspace>,
) {
    if workspace.float.view() != Some(view) {
        workspace.panel.show_chat();
    }
    view.update(cx, |view, cx| {
        for attachment in handed {
            view.attach(attachment, window, cx);
        }
    });
    cx.notify();
}
