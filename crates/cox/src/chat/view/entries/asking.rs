//! What the agent asks the human, and waits on: a permission request, its
//! questions, and the ways to log in, each a card while it waits, and a
//! line of the answer once it has one.

use cox_core::theme::{
    ASKING, ASKING_BUTTON, ASKING_EDGE, CODE_FONT, CONTROL, DIM, FOREGROUND, GROUND, PRIMARY_EDGE,
};
use coxd::chats::chat::conversation::{
    self, Check, CheckState, Content, LoginOption, Picked, Question, QuestionAnswer,
};
use coxd::chats::commands::{Command, Why};
use gpui::{
    AnyElement, Context, FontWeight, SharedString, Stateful, div, prelude::*, px, rgb, rgba,
};

use super::cards::{ASKING_TONE, answer_button, answer_card};
use super::checks::render_gathered;
use super::content::render_content;
use super::folds::{Fold, folding, line_of, line_with};
use super::work::step_title;
use crate::chat::view::ChatView;
use crate::ui::depth::{self, Stand as _};
use crate::ui::text::Writer;
use crate::ui::text::ellipsis::ellipsis;
use crate::vim::hints::Hinted as _;

impl ChatView {
    /// The card that asks the human to log in, one of the ways of
    /// `options`, while the agent waits for it, and after, the way `chosen`.
    pub(super) fn render_login(
        &self,
        index: usize,
        options: &[LoginOption],
        failed: Option<&str>,
        chosen: Option<usize>,
        writer: &mut Writer,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        if self.conversation.asked_at() == Some(index) {
            let title = conversation::login_title(failed);
            let names: Vec<String> = options.iter().map(conversation::login_label).collect();
            return render_asking(index, (&title, &[], &[]), None, &names, writer, cx);
        }
        let chosen = chosen
            .and_then(|chosen| options.get(chosen))
            .map_or("none", |option| option.name.as_str());
        div()
            .text_size(px(12.))
            .text_color(rgb(DIM))
            .child(writer.plain(&format!("Log in: {chosen}"), "\n\n"))
            .into_any_element()
    }

    /// The questions the agent asks, `message` saying what: while it waits
    /// on the human, a card of each question's options, to click, with
    /// room for their own words where it takes them, and a way to decline;
    /// once answered, a line of what they answered.
    pub(super) fn render_question(
        &self,
        index: usize,
        message: &str,
        questions: &[Question],
        answer: Option<&QuestionAnswer>,
        writer: &mut Writer,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        if self.conversation.asked_at() != Some(index) {
            let said =
                answer.map_or_else(|| "no answer".to_owned(), |answer| answer.said(questions));
            return line_of(index, None, ("?", ASKING), message, writer)
                .debug_selector(move || format!("question-{index}"))
                .child(
                    div()
                        .flex_shrink_0()
                        .max_w(px(280.))
                        .text_color(rgb(DIM))
                        .child(ellipsis(SharedString::from(said))),
                )
                .into_any_element();
        }
        let picked = self.picked(index);
        let by_a_click = self.answered_by_a_click();
        let head = line_of(index, None, ("?", ASKING), message, writer);
        let shows: Vec<AnyElement> = questions
            .iter()
            .enumerate()
            .map(|(at, question)| {
                let picked = picked.get(at).cloned().unwrap_or_default();
                render_one_question(index, at, question, &picked, by_a_click, writer, cx)
            })
            .collect();
        let send = (!by_a_click).then(|| {
            answer_button(
                ("question-send", index),
                format!("question-send-{index}"),
                "Send",
                true,
                ASKING_TONE,
            )
            .on_hint_click(cx.listener(move |view, _, window, cx| {
                view.send_answer(index, window, cx);
            }))
        });
        let decline = answer_button(
            ("question-decline", index),
            format!("question-decline-{index}"),
            "Decline",
            false,
            ASKING_TONE,
        )
        .on_hint_click(cx.listener(|view, _, window, cx| {
            view.decline_questions(window, cx);
        }));
        answer_card(
            ASKING_TONE,
            head,
            "waiting for you",
            shows,
            send.into_iter().chain([decline]),
        )
        .debug_selector(move || format!("question-{index}"))
        .into_any_element()
    }

    /// A permission request answered with `answer`, on a line that opens
    /// to what was asked, if the request showed something: for one to run
    /// a `command`, the line says what the agent said it is for, or else
    /// its gist, as the call's chip does, and opens to it laid out.
    pub(super) fn render_answered(
        &self,
        index: usize,
        (title, content, gathered): (&str, &[Content], &[Check]),
        command: Option<&Command>,
        answer: String,
        writer: &mut Writer,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        // What was asked was read when it was answered.
        let fold = Fold::Content(index);
        let open = self.folds.is_open(fold, false);
        let opens =
            (command.is_some() || !content.is_empty() || !gathered.is_empty()).then_some(open);
        let line = match command {
            Some(command) => {
                let about = match &command.why {
                    Some(Why::About(about)) => Some(about.as_str()),
                    _ => None,
                };
                let (what, said) = step_title(&command.line, true, about);
                let what = div()
                    .when(!said, |what| what.font_family(CODE_FONT))
                    .child(writer.plain(&what, "\n\n"));
                line_with(index, opens, ("?", ASKING), what)
            }
            None => line_of(index, opens, ("?", ASKING), title, writer),
        };
        let line = line.child(
            div()
                .flex_shrink_0()
                .text_color(rgb(DIM))
                .child(SharedString::from(answer)),
        );
        let line = folding(line, opens.map(|_| fold), cx);
        div()
            .flex()
            .flex_col()
            .gap_1()
            .child(line)
            .when(open, |asked| {
                asked
                    .children(
                        command
                            .map(|command| self.render_command(index, command, false, writer, cx)),
                    )
                    .children(render_gathered(index, gathered, writer))
                    .children(render_content(index, content, writer))
            })
            .into_any_element()
    }
}

/// The permission request the agent waits on: what it asks to do, and
/// its options, to click, or to choose by their numbers. One to run a
/// `command` is headed by why the agent runs it, over it laid out.
pub(super) fn render_asking(
    index: usize,
    (title, content, gathered): (&str, &[Content], &[Check]),
    command: Option<(Stateful<gpui::Div>, Stateful<gpui::Div>)>,
    options: &[String],
    writer: &mut Writer,
    cx: &mut Context<ChatView>,
) -> AnyElement {
    let options = options.iter().enumerate().map(|(i, name)| {
        answer_button(
            ("option", i),
            format!("option-{}", i + 1),
            div()
                .overflow_hidden()
                .child(ellipsis(SharedString::from(format!("{} · {name}", i + 1)))),
            i == 0,
            ASKING_TONE,
        )
        .on_hint_click(cx.listener(move |view, _, _, cx| view.choose(i, cx)))
    });
    let (head, command) = match command {
        Some((why, command)) => (why, Some(command.into_any_element())),
        None => (line_of(index, None, ("?", ASKING), title, writer), None),
    };
    // What the triggers gathered is what the human reads first, after
    // what is asked.
    let shows = command
        .into_iter()
        .chain(render_gathered(index, gathered, writer))
        .chain(render_content(index, content, writer));
    let gathering = gathered
        .iter()
        .any(|check| check.state == CheckState::Running);
    let tag = if gathering {
        "gathering"
    } else {
        "waiting for you"
    };
    answer_card(ASKING_TONE, head, tag, shows, options).into_any_element()
}

/// One of the questions the agent asks, the one at `at` on the card of
/// the entry at `index`: its header and text, if it has them, its options,
/// each with what it means, those `picked` lit, numbered when a click
/// answers it, and a button to write the human's own answer, with what
/// they wrote, where it takes one.
fn render_one_question(
    index: usize,
    at: usize,
    question: &Question,
    picked: &Picked,
    by_a_click: bool,
    writer: &mut Writer,
    cx: &mut Context<ChatView>,
) -> AnyElement {
    let header = question.header.as_deref().map(|header| {
        div()
            .text_size(px(11.))
            .font_weight(FontWeight::SEMIBOLD)
            .text_color(rgb(ASKING))
            .child(header.to_uppercase())
    });
    let text = question
        .text
        .as_deref()
        .map(|text| div().child(writer.plain(text, "\n")));
    let options = question.options.iter().enumerate().map(|(option, choice)| {
        let lit = picked.chosen.contains(&option);
        let label = if by_a_click {
            format!("{} · {}", option + 1, choice.label)
        } else {
            let mark = match (question.multiple, lit) {
                (true, true) => "☑",
                (true, false) => "☐",
                (false, true) => "◉",
                (false, false) => "○",
            };
            format!("{mark} {}", choice.label)
        };
        let description = choice.description.as_deref().map(|description| {
            div()
                .text_size(px(12.))
                .text_color(rgb(if lit { GROUND } else { DIM }))
                .child(writer.plain(description, "\n"))
        });
        let id = format!("question-{index}-{at}-option-{}", option + 1);
        div()
            .id(SharedString::from(id.clone()))
            .debug_selector(move || id)
            .flex()
            .flex_col()
            .gap(px(2.))
            .px(px(10.))
            .py(px(7.))
            .rounded(px(10.))
            .text_size(px(13.))
            .cursor_pointer()
            .map(|button| {
                if lit {
                    button
                        .bg(rgb(ASKING))
                        .border_1()
                        .border_color(rgba(PRIMARY_EDGE))
                        .shadow(depth::shadows(CONTROL))
                        .text_color(rgb(GROUND))
                        .font_weight(FontWeight::SEMIBOLD)
                } else {
                    button
                        .bg(rgb(ASKING_BUTTON))
                        .stand(CONTROL)
                        .text_color(rgb(FOREGROUND))
                        .hover(|style| style.bg(rgb(ASKING_EDGE)))
                }
            })
            .child(SharedString::from(label))
            .children(description)
            .on_hint_click(cx.listener(move |view, _, _, cx| view.pick(index, at, option, cx)))
    });
    let other = question.other.then(|| {
        let label = match &picked.other {
            Some(words) => format!("✎ {words}"),
            None if question.options.is_empty() => "✎ Write your answer…".to_owned(),
            None => "✎ Other…".to_owned(),
        };
        let id = format!("question-{index}-{at}-other");
        div()
            .id(SharedString::from(id.clone()))
            .debug_selector(move || id)
            .px(px(10.))
            .py(px(7.))
            .rounded(px(10.))
            .text_size(px(13.))
            .cursor_text()
            .sink(false)
            .text_color(rgb(if picked.other.is_some() {
                FOREGROUND
            } else {
                DIM
            }))
            .hover(|style| style.bg(rgb(ASKING_BUTTON)))
            .child(SharedString::from(label))
            .on_hint_click(cx.listener(move |view, _, window, cx| {
                view.open_other(index, at, window, cx);
            }))
    });
    div()
        .flex()
        .flex_col()
        .gap(px(6.))
        .children(header)
        .children(text)
        .children(options)
        .children(other)
        .into_any_element()
}
