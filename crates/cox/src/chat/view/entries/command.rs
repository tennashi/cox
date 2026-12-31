//! A command an agent ran, or asks to run, as the conversation shows it
//! once it is opened, or asked for: why the agent runs it, over the
//! command laid out to read, as a chat's story on the Activity page lays
//! it out (see [`coxd::chats::commands::laid_out`]), or as the agent gave
//! it, as the human asks, with a button that copies it so.

use std::cell::RefCell;
use std::collections::HashMap;
use std::path::PathBuf;
use std::rc::Rc;

use cox_core::theme::{
    ASKING, BORDER_STRONG, BUTTON, BUTTON_HOVER, CODE_FONT, DIM, FAINT, FOREGROUND, GROUND,
};
use coxd::chats::commands::{Command, Folded, LaidPiece, LaidRow, Stretch, What, Why};
use gpui::{ClipboardItem, Context, FontWeight, Stateful, div, prelude::*, px, rgb};

use super::content::Scrolled;
use super::folds::{Fold, line_with};
use crate::chat::view::ChatView;
use crate::stage::files::code::syntax_style;
use crate::ui::markdown::Text;
use crate::ui::text::Writer;
use crate::vim::hints::Hinted as _;

/// How tall a command the agent ran grows before it scrolls on its own.
/// One it asks to run shows whole.
const HEIGHT: f32 = 320.;
/// How wide what joins a row to the row before is, and how far each block
/// moves a row right: about three characters of the code, and two.
const JOINT: f32 = 24.;
const BLOCK: f32 = 15.;

/// The commands laid out last, each by the entry it is of, since a frame
/// draws them again and to lay one out parses it.
#[derive(Default)]
pub(in crate::chat::view) struct LaidOut(RefCell<HashMap<usize, Rc<Laid>>>);

/// A command laid out, and what of, to tell when that changed.
struct Laid {
    line: String,
    folder: PathBuf,
    rows: Vec<LaidRow>,
}

impl LaidOut {
    /// The `command` of the entry at `index`, run in `folder`, laid out.
    fn of(&self, index: usize, command: &Command, folder: &PathBuf) -> Rc<Laid> {
        let mut laid = self.0.borrow_mut();
        if let Some(laid) = laid.get(&index)
            && laid.line == command.line
            && laid.folder == *folder
        {
            return Rc::clone(laid);
        }
        let now = Rc::new(Laid {
            line: command.line.clone(),
            folder: folder.clone(),
            rows: command.laid_out(folder),
        });
        laid.insert(index, Rc::clone(&now));
        now
    }
}

impl ChatView {
    /// The command of the entry at `index`, if it is of one.
    pub(in crate::chat::view) fn command_at(&self, index: usize) -> Option<Command> {
        Command::of(self.conversation.entries(), index)
    }

    /// The `command` of the entry at `index`, on a ground of its own.
    /// What it feeds a program is folded at first, but where it `asks`
    /// the human to allow it, who reads all they allow.
    pub(in crate::chat::view) fn render_command(
        &self,
        index: usize,
        command: &Command,
        asks: bool,
        writer: &mut Writer,
        cx: &mut Context<Self>,
    ) -> Stateful<gpui::Div> {
        let raw = self.folds.is_open(Fold::Raw(index), false);
        let shown = if raw {
            vec![div().child(writer.plain(&command.line, "\n"))]
        } else {
            let laid = self.laid.of(index, command, &self.row.cwd);
            let mut folds = (0..).map(|at| Fold::Script(index, at, asks));
            // Nothing is joined: the rows need no room for what joins them.
            let joint = if laid.rows.iter().any(|row| row.joint.is_some()) {
                JOINT
            } else {
                0.
            };
            laid.rows
                .iter()
                .map(|row| self.render_command_row(row, joint, &mut folds, asks, writer, cx))
                .collect()
        };
        let line = command.line.clone();
        let does = div()
            .flex()
            .justify_end()
            .gap_1()
            .child(
                small_button("raw", index, if raw { "Laid out" } else { "Raw" }).on_hint_click(
                    cx.listener(move |view, _, _, cx| {
                        view.folds.flip(Fold::Raw(index));
                        cx.notify();
                    }),
                ),
            )
            .child(
                small_button("copy-command", index, "Copy").on_hint_click(move |_, _, cx| {
                    cx.write_to_clipboard(ClipboardItem::new_string(line.clone()));
                }),
            );
        let rows = div()
            .debug_selector(move || format!("command-rows-{index}"))
            .flex()
            .flex_col()
            .children(shown);
        let rows = if asks {
            rows.into_any_element()
        } else {
            Scrolled {
                id: ("command-rows", index).into(),
                tallest: px(HEIGHT),
                shown: rows,
            }
            .into_any_element()
        };
        let ground = if asks { GROUND } else { writer.code_ground() };
        div()
            .id(("command", index))
            .debug_selector(move || format!("command-{index}"))
            .w_full()
            .flex()
            .flex_col()
            .gap_1()
            .px_2()
            .py(px(6.))
            .rounded(px(8.))
            .bg(rgb(ground))
            .font_family(CODE_FONT)
            .text_size(px(12.))
            .text_color(rgb(FOREGROUND))
            .child(rows)
            .child(does)
    }

    /// A `row` of a command: what joins it to the row before, at the left
    /// edge, `joint_width` wide, and its code, over the texts it folds that
    /// are open. `folds` names the command's texts from the row on.
    fn render_command_row(
        &self,
        row: &LaidRow,
        joint_width: f32,
        folds: &mut impl Iterator<Item = Fold>,
        asks: bool,
        writer: &mut Writer,
        cx: &mut Context<Self>,
    ) -> gpui::Div {
        let joint = row.joint.as_deref();
        let joint = joint.map(|joint| writer.text(&Text::literal(joint), "\n"));
        // Copied, a row is a line, and what joins it is at its start.
        let mut joined = if joint.is_some() { " " } else { "\n" };
        let mut code: Vec<gpui::AnyElement> = Vec::new();
        let mut opened = Vec::new();
        for run in row
            .code
            .chunk_by(|a, b| matches!(a, LaidPiece::Text(_)) && matches!(b, LaidPiece::Text(_)))
        {
            if let [LaidPiece::Fold { fold: folded }] = run
                && let Some(fold) = folds.next()
            {
                let open = self.folds.is_open(fold, asks);
                code.push(fold_button(fold, folded, open, cx).into_any_element());
                if open {
                    opened.push(folded);
                }
                continue;
            }
            let texts = run.iter().filter_map(|piece| match piece {
                LaidPiece::Text(stretch) => Some(stretch),
                LaidPiece::Fold { .. } => None,
            });
            let text = colored(texts);
            code.push(
                div()
                    .min_w_0()
                    .child(writer.text(&text, joined))
                    .into_any_element(),
            );
            joined = " ";
        }
        let bodies: Vec<_> = opened
            .into_iter()
            .map(|folded| {
                let line_end = Stretch("\n".to_owned(), None);
                let lines: Vec<&Stretch> = folded
                    .lines
                    .iter()
                    .enumerate()
                    .flat_map(|(at, line)| (at > 0).then_some(&line_end).into_iter().chain(line))
                    .collect();
                div()
                    .my(px(3.))
                    .pl_2()
                    .border_l_2()
                    .border_color(rgb(BORDER_STRONG))
                    .text_color(rgb(DIM))
                    .child(writer.text(&colored(lines), "\n"))
            })
            .collect();
        #[expect(
            clippy::cast_precision_loss,
            reason = "blocks are not nested millions deep"
        )]
        let gutter = joint_width + BLOCK * row.depth as f32;
        div()
            .flex()
            .child(
                div()
                    .flex_shrink_0()
                    .w(px(gutter))
                    .text_color(rgb(DIM))
                    .children(joint),
            )
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .child(div().flex().flex_wrap().gap_x_1().children(code))
                    .children(bodies),
            )
    }

    /// The head of the card that asks to run `command`: what the agent
    /// said it is for, or else that it is one, over what the agent said
    /// before it asked, if anything, which may be of more.
    pub(super) fn render_why(
        index: usize,
        command: &Command,
        writer: &mut Writer,
    ) -> Stateful<gpui::Div> {
        let (what, said) = match &command.why {
            Some(Why::About(about)) => (about.as_str(), None),
            Some(Why::Said(said)) => ("Run this command?", Some(said)),
            None => ("Run this command?", None),
        };
        let what = div()
            .debug_selector(move || format!("why-{index}"))
            .text_color(rgb(FOREGROUND))
            .font_weight(FontWeight::SEMIBOLD)
            .child(writer.plain(what, "\n\n"));
        let said = said.map(|said| {
            div()
                .text_size(px(12.))
                .text_color(rgb(DIM))
                .child(writer.plain(&format!("Said before: {said}"), "\n"))
        });
        let why = div().flex().flex_col().gap_1().child(what).children(said);
        line_with(index, None, ("?", ASKING), why)
    }
}

/// `stretches` as one piece of text, in their colors.
fn colored<'a>(stretches: impl IntoIterator<Item = &'a Stretch>) -> Text {
    Text::colored(stretches.into_iter().map(|Stretch(text, what)| {
        let color = what.map(|what| match what {
            What::Syntax(highlight) => syntax_style(highlight).0,
            What::Quiet => FAINT,
        });
        (text.as_str(), color)
    }))
}

/// What opens and closes `folded`, the text of a command that `fold`
/// folds: its language, if Cox knows it, and how many lines it has.
fn fold_button(
    fold: Fold,
    folded: &Folded,
    open: bool,
    cx: &mut Context<ChatView>,
) -> Stateful<gpui::Div> {
    let count = folded.lines.len();
    let mark = if open { "▾" } else { "▸" };
    let language = folded
        .language
        .map_or_default(|language| format!("{language} · "));
    let lines = if count == 1 { "line" } else { "lines" };
    let (index, at) = match fold {
        Fold::Script(index, at, _) => (index, at),
        _ => (0, 0),
    };
    let name = format!("script-{index}-{at}");
    look(div().id(gpui::ElementId::Name(name.clone().into())))
        .debug_selector(move || name)
        .child(format!("{mark} {language}{count} {lines}"))
        .on_hint_click(cx.listener(move |view, _, _, cx| {
            view.folds.flip(fold);
            cx.notify();
        }))
}

/// A small button of the command of the entry at `index`, which says
/// `label`.
fn small_button(name: &'static str, index: usize, label: &'static str) -> Stateful<gpui::Div> {
    look(div().id((name, index)))
        .debug_selector(move || format!("{name}-{index}"))
        .child(label)
}

/// `button` as the buttons among a command's code look.
fn look(button: Stateful<gpui::Div>) -> Stateful<gpui::Div> {
    button
        .flex_shrink_0()
        .px_1()
        .rounded_sm()
        .font_family(cox_core::theme::UI_FONT)
        .text_size(px(11.))
        .text_color(rgb(DIM))
        .bg(rgb(BUTTON))
        .cursor_pointer()
        .hover(|style| style.bg(rgb(BUTTON_HOVER)))
}
