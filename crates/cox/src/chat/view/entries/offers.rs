//! What the agent and Cox offer the human: a name, an icon or what the
//! project is, as the agent proposes it, and to keep in the wiki what the
//! chat learned.

use cox_core::theme::{DIM, LINK};
use coxd::chats::chat::conversation::{Answer, Proposal, Proposed};
use gpui::{AnyElement, Context, FontWeight, SharedString, div, prelude::*, px, rgb};

use super::cards::{OFFERING_TONE, answer_button, answer_card, card_head};
use super::folds::line_of;
use crate::chat::view::ChatView;
use crate::ui::text::Writer;
use crate::ui::text::ellipsis::ellipsis;
use crate::vim::hints::Hinted as _;

/// How big the icon an agent proposes for its project is drawn on the
/// card that proposes it, square.
const PROPOSED_ICON: f32 = 64.;

/// How big that icon is drawn on the line the card leaves once the human
/// answered it, square.
const ANSWERED_ICON: f32 = 16.;

/// The icon kept as `file`, as the rail draws a project's, rounded,
/// `size` points square.
fn icon_of(file: &str, size: f32) -> Option<AnyElement> {
    let (path, _) = coxd::kept::media::kept(file)?;
    Some(
        gpui::img(path)
            .size(px(size))
            .flex_shrink_0()
            .rounded(px(size / 4.))
            .into_any_element(),
    )
}

/// What the agent proposed: while the human has not answered it, a card
/// that shows it as its kind does, with why the agent proposes it, and
/// buttons to carry it out or to let it be; then a line that says what
/// they did.
pub(super) fn render_proposal(
    index: usize,
    Proposal {
        proposed,
        why,
        answer,
    }: &Proposal,
    writer: &mut Writer,
    cx: &mut Context<ChatView>,
) -> AnyElement {
    let (mark, selector, title) = match proposed {
        Proposed::Name(name) => ("✎", "name-proposal", format!("Proposed name: {name}")),
        Proposed::About(about) => (
            "✎",
            "about-proposal",
            format!("What the project is: {about}"),
        ),
        Proposed::Icon { from, .. } => (
            "✎",
            "icon-proposal",
            format!("Proposed icon, from `{from}`"),
        ),
        Proposed::Project { name, .. } => {
            ("✦", "project-proposal", format!("Proposed project: {name}"))
        }
    };
    let selector = move || format!("{selector}-{index}");
    if let Some(answer) = answer {
        let done = match (proposed, answer) {
            (_, Answer::Dismissed) => "let be",
            (Proposed::Name(_), _) => "renamed",
            (Proposed::Project { .. }, _) => "made",
            (Proposed::About(_) | Proposed::Icon { .. }, _) => "set",
        };
        let icon = match proposed {
            Proposed::Icon { file, .. } => icon_of(file, ANSWERED_ICON),
            _ => None,
        };
        return line_of(index, None, (mark, LINK), &title, writer)
            .debug_selector(selector)
            .children(icon)
            .child(div().flex_shrink_0().text_color(rgb(DIM)).child(done))
            .into_any_element();
    }
    let (head, tag, (set, set_label), dismiss) = card_words(proposed);
    let button = |name: &'static str, label: &'static str, first: bool| {
        let id = format!("{name}-{index}");
        answer_button(
            SharedString::from(id.clone()),
            id,
            label,
            first,
            OFFERING_TONE,
        )
    };
    let buttons = [
        button(set, set_label, true).on_hint_click(cx.listener(move |view, _, _, cx| {
            view.answer_proposal(index, Answer::Set, cx);
        })),
        button(dismiss, "Dismiss", false).on_hint_click(cx.listener(move |view, _, _, cx| {
            view.answer_proposal(index, Answer::Dismissed, cx);
        })),
    ];
    answer_card(
        OFFERING_TONE,
        card_head(mark, OFFERING_TONE, head),
        tag,
        render_proposed(proposed, why.as_deref(), writer),
        buttons,
    )
    .debug_selector(selector)
    .into_any_element()
}

/// What the card of what was proposed says, as its kind does: its head,
/// the tag at its right, the button that carries it out, by its name and
/// label, and the name of the one that lets it be.
fn card_words(
    proposed: &Proposed,
) -> (
    &'static str,
    &'static str,
    (&'static str, &'static str),
    &'static str,
) {
    match proposed {
        Proposed::Name(_) => (
            "Proposed name",
            "for the project, and its folder",
            ("rename-project", "Rename"),
            "dismiss-name",
        ),
        Proposed::About(_) => (
            "About the project",
            "each chat is told it first",
            ("set-about", "Set"),
            "dismiss-about",
        ),
        Proposed::Icon { .. } => (
            "Proposed icon",
            "for the project, on the rail",
            ("set-icon", "Set"),
            "dismiss-icon",
        ),
        Proposed::Project { .. } => (
            "Proposed project",
            "this chat moves into it",
            ("make-project", "Make project"),
            "dismiss-project",
        ),
    }
}

/// What the card of what was proposed shows: a name, what the project
/// is, or the icon; then `why` the agent proposes it, if it said.
fn render_proposed(
    proposed: &Proposed,
    why: Option<&str>,
    writer: &mut Writer,
) -> impl Iterator<Item = AnyElement> {
    let named = |name: &str| {
        div()
            .text_size(px(14.))
            .font_weight(FontWeight::SEMIBOLD)
            .child(SharedString::from(name.to_owned()))
            .into_any_element()
    };
    let shown = match proposed {
        Proposed::Name(name) | Proposed::Project { name } => named(name),
        Proposed::About(about) => div()
            .text_size(px(14.))
            .child(writer.markdown(about))
            .into_any_element(),
        Proposed::Icon { file, from } => div()
            .flex()
            .items_center()
            .gap_3()
            .children(icon_of(file, PROPOSED_ICON))
            .child(
                div()
                    .min_w_0()
                    .text_size(px(12.))
                    .text_color(rgb(DIM))
                    .child(ellipsis(SharedString::from(from.clone()))),
            )
            .into_any_element(),
    };
    let why = why.map(|why| {
        div()
            .text_size(px(12.))
            .text_color(rgb(DIM))
            .child(writer.markdown(why))
            .into_any_element()
    });
    [Some(shown), why].into_iter().flatten()
}

/// Cox's card asking the human whether to keep what a chat learned in
/// the wiki, at the milestone `why` says, with "Save to wiki" and "Not
/// now", or, once they chose, a line saying which.
pub(super) fn render_keep(
    index: usize,
    why: &str,
    kept: Option<bool>,
    writer: &mut Writer,
    cx: &mut Context<ChatView>,
) -> AnyElement {
    let title = format!("{why} Keep it in the wiki?");
    if let Some(kept) = kept {
        let answer = if kept { "asked to save" } else { "not now" };
        return line_of(index, None, ("✎", LINK), &title, writer)
            .debug_selector(move || format!("keep-{index}"))
            .child(div().flex_shrink_0().text_color(rgb(DIM)).child(answer))
            .into_any_element();
    }
    let button = |name: &'static str, label: &'static str, first: bool| {
        let id = format!("{name}-{index}");
        answer_button(
            SharedString::from(id.clone()),
            id,
            label,
            first,
            OFFERING_TONE,
        )
    };
    let buttons = [
        button("keep-in-wiki", "Save to wiki", true).on_hint_click(cx.listener(
            move |view, _, _, cx| {
                view.answer_keep(index, true, cx);
            },
        )),
        button("keep-not-now", "Not now", false).on_hint_click(cx.listener(
            move |view, _, _, cx| {
                view.answer_keep(index, false, cx);
            },
        )),
    ];
    let shows = [div()
        .text_color(rgb(DIM))
        .child(writer.plain(
            "Keep what was learned in the wiki, for the agents of every project to find again?",
            "\n\n",
        ))
        .into_any_element()];
    answer_card(
        OFFERING_TONE,
        card_head("✎", OFFERING_TONE, writer.plain(why, "\n")),
        "keep it?",
        shows,
        buttons,
    )
    .debug_selector(move || format!("keep-{index}"))
    .into_any_element()
}
