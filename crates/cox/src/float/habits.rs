//! The human's habits in the standing thread's float: how they would have
//! the thread work, said once, for them to see, change and remove.
//!
//! coxd keeps the habits and lists them with the thread (see
//! [`coxd::daemon::wire::StandingRow::habits`]). The float's head has a
//! toggle, `Habits`, with how many hold. Opened, a panel folds out between
//! the wakes booked and the conversation: a row for each habit, with
//! `Learned` when the thread wrote it and, under its text, the human's
//! words it wrote it from; `Edit`, which puts the text in an input in its
//! place; and `Remove`. Under the rows is the input of a new one.
//!
//! What the human does goes to coxd as a [`HabitEdit`], and the rows
//! change only as coxd lists the habits again: the window keeps none of
//! its own. coxd answers nothing to an edit it refuses, so the window
//! sends none it would refuse (see [`rule`]).

use cox_core::store::{Habit, Wrote};
use coxd::daemon::wire::{HabitEdit, ToDaemon};
use coxd::reading::theme::{BORDER, DIM, FAINT, FOREGROUND, HOVER, INPUT_RADIUS, TEXT_SM, TEXT_XS};
use gpui::{
    App, Context, Entity, FocusHandle, Focusable as _, MouseButton, ScrollHandle, SharedString,
    Subscription, Window, div, prelude::*, px, rgb,
};

use super::{Float, row_button};
use crate::ui::depth::Stand as _;
use crate::ui::input::{Blurred, LineInput, Submitted};
use crate::ui::text::ellipsis::ellipsis;
use crate::vim::hints::Hinted as _;
use crate::workspace::Workspace;

gpui::actions!(
    cox,
    [
        /// Gives up what the human types of a habit: the habit keeps its
        /// text, and the keyboard goes back to the thread's composer.
        GiveUpHabit,
    ]
);

/// The key context of the panel, while one of its inputs has the
/// keyboard.
pub(super) const HABITS: &str = "Habits";

/// How many habits hold at once, and how long one is, in characters, at
/// most: what coxd refuses beyond (see `coxd::daemon::standing::habits`).
const HABITS_MOST: usize = 30;
const HABIT_MOST: usize = 300;

/// How tall the panel is at most, and how much of the float's height: the
/// rows scroll in it, so that the conversation keeps its room.
const TALLEST: f32 = 220.;
const TALLEST_OF_FLOAT: f32 = 0.4;

/// What the human does with their habits in the float.
#[derive(Default)]
pub(super) enum Panel {
    /// Folded under the head: the toggle alone shows.
    #[default]
    Closed,
    Open(Open),
}

/// The panel folded out.
pub(super) struct Open {
    /// The input of a new habit, with what the human typed of one.
    new: Entity<LineInput>,
    /// The habit whose text the human changes, if they do.
    editing: Option<Editing>,
    /// Where the rows are scrolled to.
    scroll: ScrollHandle,
    _heard: [Subscription; 2],
}

/// A habit whose text the human changes, in an input in its row.
struct Editing {
    habit: i64,
    /// The habit's text as coxd last listed it: an input that still
    /// holds it was not typed in.
    listed: String,
    input: Entity<LineInput>,
    _heard: [Subscription; 3],
}

/// What a row says of a habit.
#[derive(Debug, PartialEq, Eq)]
pub struct Says<'a> {
    pub text: &'a str,
    /// The human's words the thread wrote it from, when the thread did:
    /// the row says `Learned`, and `From` with the words.
    pub learned: Option<&'a str>,
}

/// What the row of `habit` says.
#[must_use]
pub fn says(habit: &Habit) -> Says<'_> {
    Says {
        text: &habit.text,
        learned: match &habit.by {
            Wrote::Human => None,
            Wrote::Thread { said } => Some(said),
        },
    }
}

/// What the toggle in the float's head says while `holding` habits hold.
#[must_use]
pub fn label(holding: usize) -> String {
    if holding == 0 {
        "Habits".to_owned()
    } else {
        format!("Habits {holding}")
    }
}

/// `typed` as the one rule a habit is, as coxd keeps it, on one line with
/// single spaces; none when coxd would refuse it, as empty or too long.
fn rule(typed: &str) -> Option<String> {
    let rule = typed.split_whitespace().collect::<Vec<_>>().join(" ");
    (!rule.is_empty() && rule.chars().count() <= HABIT_MOST).then_some(rule)
}

/// An input of a habit's text, which holds no more than a habit may be
/// long.
fn input(text: &str, cx: &mut Context<Workspace>) -> (Entity<LineInput>, Subscription) {
    let input = cx.new(|cx| {
        let mut input = LineInput::wrapping(cx);
        input.set_text(text, cx);
        input
    });
    let held = cx.observe(&input, |_, input, cx| {
        input.update(cx, |input, cx| {
            if input.is_composing() {
                return;
            }
            let text = input.text();
            if let Some((end, _)) = text.char_indices().nth(HABIT_MOST) {
                let (text, cursor) = (text[..end].to_owned(), input.cursor().min(end));
                input.set_text_at(&text, cursor, cx);
            }
        });
    });
    (input, held)
}

/// The box of `input`, named `selector`, sunk in, with a ring while it
/// has the keyboard, which is `keyboard`.
fn boxed(
    selector: String,
    input: &Entity<LineInput>,
    keyboard: Option<&FocusHandle>,
    cx: &App,
) -> gpui::Div {
    let focused = keyboard == Some(&input.focus_handle(cx));
    div()
        .debug_selector(move || selector)
        .min_h(px(26.))
        .px(px(8.))
        .py(px(4.))
        .sink(focused)
        .rounded(px(INPUT_RADIUS))
        .text_size(px(TEXT_SM))
        .text_color(rgb(FOREGROUND))
        .child(input.clone())
}

/// The row of `habit`: `Learned` when the thread wrote it, its text, or
/// the input the human changes it in, the human's words it was written
/// from, and what changes and removes it.
fn row(
    habit: &Habit,
    editing: Option<&Editing>,
    keyboard: Option<&FocusHandle>,
    cx: &mut Context<Workspace>,
) -> gpui::Div {
    let id = habit.id;
    let says = says(habit);
    let learned = says.learned.map(|_| {
        div()
            .debug_selector(move || format!("float-habit-learned-{id}"))
            .flex_none()
            .px(px(6.))
            .rounded_full()
            .border_1()
            .border_color(rgb(BORDER))
            .text_size(px(TEXT_XS))
            .text_color(rgb(DIM))
            .child("Learned")
    });
    let from = says.learned.map(|said| {
        div()
            .debug_selector(move || format!("float-habit-from-{id}"))
            .text_size(px(TEXT_XS))
            .text_color(rgb(FAINT))
            .child(ellipsis(format!("From \"{}\"", said.replace('\n', " "))))
    });
    let text = match editing {
        Some(editing) => boxed(
            format!("float-habit-input-{id}"),
            &editing.input,
            keyboard,
            cx,
        ),
        None => div()
            .text_color(rgb(FOREGROUND))
            .child(SharedString::from(says.text.to_owned())),
    };
    let edit = editing.is_none().then(|| {
        row_button(format!("float-habit-edit-{id}"), "Edit").on_hint_click(cx.listener(
            move |workspace, _, window, cx| {
                workspace.float.edit_habit(id, window, cx);
            },
        ))
    });
    let remove = row_button(format!("float-habit-remove-{id}"), "Remove").on_hint_click(
        cx.listener(move |workspace, _, window, cx| {
            workspace.float.remove_habit(id, window, cx);
        }),
    );
    div()
        .debug_selector(move || format!("float-habit-{id}"))
        .pl(px(12.))
        .pr(px(8.))
        .py(px(4.))
        .flex()
        .items_start()
        .gap(px(8.))
        .text_size(px(TEXT_SM))
        .children(learned)
        .child(
            div()
                .flex_1()
                .min_w_0()
                .flex()
                .flex_col()
                .gap(px(2.))
                .child(text)
                .children(from),
        )
        .children(edit)
        .child(remove)
}

impl Float {
    /// The human's habits, as coxd last listed them, the first kept
    /// first.
    #[must_use]
    pub fn habits(&self) -> &[Habit] {
        self.row.as_ref().map_or(&[], |row| &row.habits)
    }

    /// What the toggle in the float's head says.
    #[must_use]
    pub fn habits_label(&self) -> String {
        label(self.habits().len())
    }

    /// Whether the panel of the habits is folded out.
    #[must_use]
    pub const fn habits_open(&self) -> bool {
        matches!(self.habits, Panel::Open(_))
    }

    /// The habit whose text the human changes, and what its input holds.
    #[must_use]
    pub fn habit_edited(&self, cx: &App) -> Option<(i64, String)> {
        let Panel::Open(open) = &self.habits else {
            return None;
        };
        let editing = open.editing.as_ref()?;
        Some((editing.habit, editing.input.read(cx).text().to_owned()))
    }

    /// What the human typed of a new habit, while the panel is folded
    /// out.
    #[must_use]
    pub fn habit_typed(&self, cx: &App) -> Option<String> {
        let Panel::Open(open) = &self.habits else {
            return None;
        };
        Some(open.new.read(cx).text().to_owned())
    }

    /// Folds the panel out, or folds it away, which keeps a text the
    /// human was changing, as the keyboard leaving it does.
    fn toggle_habits(&mut self, window: &mut Window, cx: &mut Context<Workspace>) {
        if let Panel::Open(open) = &self.habits {
            let typing = open.new.focus_handle(cx).is_focused(window);
            self.save_habit(window, cx);
            self.habits = Panel::Closed;
            if typing {
                self.keyboard_to_thread(window, cx);
            }
        } else {
            let (new, held) = input("", cx);
            new.update(cx, |input, cx| input.set_placeholder("New habit", cx));
            let kept = cx.subscribe_in(&new, window, |workspace, _, Submitted, _, cx| {
                workspace.float.keep_habit(cx);
            });
            self.habits = Panel::Open(Open {
                new,
                editing: None,
                scroll: ScrollHandle::new(),
                _heard: [kept, held],
            });
        }
        cx.notify();
    }

    /// Keeps what the input of a new habit holds, unless coxd would
    /// refuse it, and empties the input.
    fn keep_habit(&self, cx: &mut Context<Workspace>) {
        let Panel::Open(open) = &self.habits else {
            return;
        };
        let habits = self.habits();
        let Some(text) = rule(open.new.read(cx).text())
            .filter(|text| habits.len() < HABITS_MOST && habits.iter().all(|h| h.text != *text))
        else {
            return;
        };
        self.link.send(ToDaemon::Habit(HabitEdit::Keep { text }));
        open.new.update(cx, LineInput::clear);
    }

    /// Puts the text of the habit `habit` in an input in its row, which
    /// takes the keyboard, once a text the human was changing is kept.
    fn edit_habit(&mut self, habit: i64, window: &mut Window, cx: &mut Context<Workspace>) {
        self.save_habit(window, cx);
        let Some(listed) = self.habits().iter().find(|held| held.id == habit) else {
            return;
        };
        let listed = listed.text.clone();
        let Panel::Open(open) = &mut self.habits else {
            return;
        };
        let (input, held) = input(&listed, cx);
        let saved = cx.subscribe_in(&input, window, |workspace, _, Submitted, window, cx| {
            workspace.float.save_habit(window, cx);
        });
        let left = cx.subscribe_in(&input, window, |workspace, input, Blurred, window, cx| {
            if workspace.float.edits_in(input) {
                workspace.float.save_habit(window, cx);
            }
        });
        window.focus(&input.focus_handle(cx));
        open.editing = Some(Editing {
            habit,
            listed,
            input,
            _heard: [saved, left, held],
        });
        cx.notify();
    }

    /// Whether `input` is where the human changes a habit's text now.
    fn edits_in(&self, input: &Entity<LineInput>) -> bool {
        let Panel::Open(open) = &self.habits else {
            return false;
        };
        open.editing
            .as_ref()
            .is_some_and(|editing| editing.input == *input)
    }

    /// Ends the change of a habit's text, if there is one, and answers
    /// what it was. The keyboard, if its input had it, goes to the
    /// thread's composer.
    fn end_edit(&mut self, window: &mut Window, cx: &mut Context<Workspace>) -> Option<Editing> {
        let Panel::Open(open) = &mut self.habits else {
            return None;
        };
        let editing = open.editing.take()?;
        if editing.input.focus_handle(cx).is_focused(window) {
            self.keyboard_to_thread(window, cx);
        }
        cx.notify();
        Some(editing)
    }

    /// Keeps the text the human gave a habit, when it is another than
    /// the habit has and one coxd would not refuse; the habit keeps its
    /// text otherwise.
    pub(super) fn save_habit(&mut self, window: &mut Window, cx: &mut Context<Workspace>) {
        let Some(editing) = self.end_edit(window, cx) else {
            return;
        };
        let habit = editing.habit;
        if let Some(text) = rule(editing.input.read(cx).text())
            .filter(|text| self.habits().iter().all(|held| held.text != *text))
        {
            self.link
                .send(ToDaemon::Habit(HabitEdit::Change { habit, text }));
        }
    }

    /// Gives up what the human types in the panel: a habit they were
    /// changing keeps its text, and the keyboard goes to the thread's
    /// composer. What they typed of a new one stays in its input.
    pub(super) fn give_up_habit(&mut self, window: &mut Window, cx: &mut Context<Workspace>) {
        if self.end_edit(window, cx).is_none() {
            self.keyboard_to_thread(window, cx);
        }
    }

    /// Takes back the habit `habit`, and what the human was changing of
    /// it.
    fn remove_habit(&mut self, habit: i64, window: &mut Window, cx: &mut Context<Workspace>) {
        if self
            .habit_edited(cx)
            .is_some_and(|(edited, _)| edited == habit)
        {
            self.end_edit(window, cx);
        }
        self.link.send(ToDaemon::Habit(HabitEdit::Remove { habit }));
    }

    /// Gives the keyboard to the thread's composer, or to the float
    /// until the thread has its view.
    pub(super) fn keyboard_to_thread(&self, window: &mut Window, cx: &App) {
        match &self.view {
            Some(view) => window.focus(&view.focus_handle(cx)),
            None => window.focus(&self.focus),
        }
    }

    /// Scrolls the rows to the last habit, which is the new one, when
    /// coxd lists more of them than the `before` it listed last.
    pub(super) fn show_new_habit(&self, before: usize) {
        if let Panel::Open(open) = &self.habits
            && self.habits().len() > before
        {
            open.scroll.scroll_to_bottom();
        }
    }

    /// Has the input the human changes a habit in follow the habit as
    /// coxd lists it now: it takes the habit's text unless the human
    /// typed in it, and goes with a habit that is gone.
    pub(super) fn follow_habit_edited(&mut self, window: &mut Window, cx: &mut Context<Workspace>) {
        let Some((habit, typed)) = self.habit_edited(cx) else {
            return;
        };
        let Some(now) = self.habits().iter().find(|held| held.id == habit) else {
            self.end_edit(window, cx);
            return;
        };
        let now = now.text.clone();
        let Panel::Open(Open {
            editing: Some(editing),
            ..
        }) = &mut self.habits
        else {
            return;
        };
        if typed == editing.listed && typed != now {
            editing
                .input
                .update(cx, |input, cx| input.set_text(&now, cx));
        }
        editing.listed = now;
    }

    /// The toggle in the float's head: `Habits`, with how many hold.
    pub(super) fn render_habits_toggle(
        &self,
        cx: &mut Context<Workspace>,
    ) -> impl IntoElement + use<> {
        let open = self.habits_open();
        row_button("float-habits".to_owned(), self.habits_label())
            .when(open, |toggle| {
                toggle.bg(rgb(HOVER)).text_color(rgb(FOREGROUND))
            })
            // The head under it drags the float.
            .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
            .on_hint_click(cx.listener(|workspace, _, window, cx| {
                workspace.float.toggle_habits(window, cx);
            }))
    }

    /// The panel, while it is folded out, in a float `height` tall: the
    /// rows, which scroll, and under them the input of a new habit,
    /// unless as many hold as may.
    pub(super) fn render_habits(
        &self,
        height: gpui::Pixels,
        window: &Window,
        cx: &mut Context<Workspace>,
    ) -> Option<gpui::Div> {
        let Panel::Open(open) = &self.habits else {
            return None;
        };
        let keyboard = window.focused(cx);
        let habits = self.habits();
        let rows: Vec<gpui::Div> = habits
            .iter()
            .map(|habit| {
                let editing = open.editing.as_ref();
                let editing = editing.filter(|editing| editing.habit == habit.id);
                row(habit, editing, keyboard.as_ref(), cx)
            })
            .collect();
        let new = (habits.len() < HABITS_MOST).then(|| {
            div()
                .flex_none()
                .pl(px(12.))
                .pr(px(8.))
                .py(px(4.))
                .child(boxed(
                    "float-habit-new".to_owned(),
                    &open.new,
                    keyboard.as_ref(),
                    cx,
                ))
        });
        Some(
            div()
                .debug_selector(|| "float-habits-panel".to_owned())
                .key_context(HABITS)
                .on_action(cx.listener(|workspace, _: &GiveUpHabit, window, cx| {
                    workspace.float.give_up_habit(window, cx);
                }))
                .flex_shrink()
                .min_h_0()
                .max_h(px(TALLEST).min(height * TALLEST_OF_FLOAT))
                .py(px(3.))
                .flex()
                .flex_col()
                .border_b_1()
                .border_color(rgb(BORDER))
                .child(
                    div()
                        .id("float-habits-rows")
                        .flex_shrink()
                        .min_h_0()
                        .overflow_y_scroll()
                        .track_scroll(&open.scroll)
                        .flex()
                        .flex_col()
                        .children(rows),
                )
                .children(new),
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_toggle_says_how_many_habits_hold() {
        assert_eq!(label(0), "Habits");
        assert_eq!(label(3), "Habits 3");
    }

    #[test]
    fn a_row_says_learned_and_the_human_s_words_only_of_a_habit_the_thread_wrote() {
        let habit = |by| Habit {
            id: 1,
            text: "Report in Japanese.".to_owned(),
            by,
            kept: 0,
        };

        assert_eq!(says(&habit(Wrote::Human)).learned, None);
        let said = "\u{65e5}\u{672c}\u{8a9e}\u{3067}\u{5831}\u{544a}\u{3057}\u{3066}".to_owned();
        assert_eq!(
            says(&habit(Wrote::Thread { said })).learned,
            Some("\u{65e5}\u{672c}\u{8a9e}\u{3067}\u{5831}\u{544a}\u{3057}\u{3066}")
        );
    }

    #[test]
    fn a_text_coxd_would_refuse_is_no_habit() {
        assert_eq!(
            rule("  Report \n in  Japanese. "),
            Some("Report in Japanese.".to_owned())
        );
        assert_eq!(rule(" \n "), None);
        assert_eq!(
            rule(&"\u{5b57}".repeat(HABIT_MOST)),
            Some("\u{5b57}".repeat(HABIT_MOST))
        );
        assert_eq!(rule(&"\u{5b57}".repeat(HABIT_MOST + 1)), None);
    }
}
