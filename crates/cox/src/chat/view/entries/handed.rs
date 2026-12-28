//! What the human handed the chat, over the input and in the conversation:
//! a picture, or a chip of where it is from.

use cox_core::theme::{BUTTON, FAINT, FOREGROUND};
use coxd::chats::chat::conversation::Attachment;
use gpui::{AnyElement, Context, SharedString, Stateful, div, prelude::*, px, rgb};

use super::tiles::fitted;
use crate::chat::view::ChatView;
use crate::vim::hints::Hinted as _;

/// How big the tile of a picture the human hands the chat is over the
/// input, each way.
pub(in crate::chat::view) const TILE: f32 = 56.;

/// The most a picture the human handed takes of the conversation, across
/// and down.
const HANDED_WIDTH: f32 = 240.;
const HANDED_HEIGHT: f32 = 160.;

/// Where what the human handed is drawn.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(in crate::chat::view) enum Where {
    /// Over the input: a picture as a square tile.
    Composer,
    /// In the conversation: a picture as big as it is, as far as fits.
    Conversation,
}

impl ChatView {
    /// What the human handed the chat with the line before, a chip each,
    /// or, for a picture, the picture, which a click opens: the picture,
    /// or where a chip is from, when it is a file or a page.
    pub(super) fn render_attached_entry(
        index: usize,
        attached: &[Attachment],
        cx: &mut Context<Self>,
    ) -> AnyElement {
        div()
            .debug_selector(|| format!("attached-{index}"))
            .flex()
            .flex_wrap()
            .items_end()
            .gap(px(6.))
            .pb(px(12.))
            .children(attached.iter().enumerate().map(|(at, attachment)| {
                let link = link_of(attachment);
                let id = format!("attached-{index}-{at}");
                handed_shown(
                    SharedString::from(id.clone()).into(),
                    attachment,
                    Where::Conversation,
                )
                .debug_selector(move || id.clone())
                .on_hint_click(cx.listener(move |view, _, window, cx| {
                    if let Some(link) = &link {
                        view.show_link(link, window, cx);
                    }
                }))
            }))
            .into_any_element()
    }
}

/// What the human handed the chat, drawn, named `id`: its picture, when
/// it has one, with its name where the mouse rests, or else its chip.
pub(in crate::chat::view) fn handed_shown(
    id: gpui::ElementId,
    attachment: &Attachment,
    at: Where,
) -> Stateful<gpui::Div> {
    let kept = attachment
        .picture
        .as_ref()
        .and_then(|picture| Some((picture, coxd::kept::media::block_of(picture)?.0)));
    let Some((picture, path)) = kept else {
        return attachment_chip(id, attachment);
    };
    let shown = match at {
        // A box of the tile's size around the picture, which cuts off
        // what of it is past the square: the picture alone takes the
        // width its shape gives it.
        Where::Composer => div()
            .size(px(TILE))
            .flex_none()
            .rounded(px(8.))
            .overflow_hidden()
            .child(
                gpui::img(path)
                    .size(px(TILE))
                    .object_fit(gpui::ObjectFit::Cover),
            ),
        Where::Conversation => div().max_w_full().child(
            gpui::img(path)
                .w(px(fitted(picture.size(), (HANDED_WIDTH, HANDED_HEIGHT))))
                .max_w_full()
                .object_fit(gpui::ObjectFit::Contain)
                .rounded(px(8.)),
        ),
    };
    let said: String = attachment
        .text
        .lines()
        .take(12)
        .collect::<Vec<_>>()
        .join("\n");
    let tip = if said.is_empty() {
        attachment.label.clone()
    } else {
        format!("{}\n\n{said}", attachment.label)
    };
    div()
        .id(id)
        .flex()
        .flex_none()
        .items_start()
        .gap(px(2.))
        .max_w_full()
        .cursor_pointer()
        .tooltip(crate::ui::tip(tip))
        .child(shown)
}

/// Where a click on what the human handed opens it: its picture, on the
/// stage, when it has one, or else where it is from, when that opens.
pub(in crate::chat::view) fn link_of(attachment: &Attachment) -> Option<String> {
    match &attachment.picture {
        Some(picture) => Some(picture.link()),
        None => opens(&attachment.uri).then(|| attachment.uri.clone()),
    }
}

/// A chip of what the human handed the chat, named `id`: where it is
/// from, and, where the mouse rests, the start of what it says.
fn attachment_chip(id: gpui::ElementId, attachment: &Attachment) -> Stateful<gpui::Div> {
    let shown: String = attachment
        .text
        .lines()
        .take(12)
        .collect::<Vec<_>>()
        .join("\n");
    let uri = attachment.uri.clone();
    div()
        .id(id)
        .h(px(24.))
        .max_w(px(260.))
        .pl(px(9.))
        .pr(px(5.))
        .flex()
        .items_center()
        .gap(px(4.))
        .rounded(px(12.))
        .bg(rgb(BUTTON))
        .text_size(px(12.))
        .text_color(rgb(FAINT))
        .when(opens(&uri), |chip| {
            chip.cursor_pointer()
                .hover(|style| style.text_color(rgb(FOREGROUND)))
        })
        .tooltip(crate::ui::tip(format!("{}\n\n{shown}", attachment.uri)))
        .child(
            div()
                .min_w_0()
                .overflow_hidden()
                .whitespace_nowrap()
                .text_ellipsis()
                .child(attachment.label.clone()),
        )
}

/// Whether a click on a chip of what the human handed opens where it is
/// from: a file or a page does, a plugin's too, and the conversation, a
/// terminal, the settings or a region of the window, which no address
/// shows, do not.
fn opens(uri: &str) -> bool {
    ![
        "cox://chat/",
        "cox://terminal",
        "cox://settings",
        "cox://region",
    ]
    .iter()
    .any(|shown| uri.starts_with(shown))
}
