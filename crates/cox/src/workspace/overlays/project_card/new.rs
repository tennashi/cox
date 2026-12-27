//! The card where the human makes a project, over the window, which the
//! plus at the foot of the rail opens, as its keys do: the name the project
//! is to have, which is its folder's, or none, for a project with nothing
//! set yet, as `untitled-1`; what it is; and its first directory, by its
//! name or the URL of a Git repository. Tab goes from an input to the
//! next. Nothing is made until Enter, or
//! Create: Escape, the ×, or a click beside the card closes it with no
//! project made, and no folder.

use std::path::PathBuf;

use coxd::daemon::wire::Draft;
use coxd::placement::Placement;
use coxd::reading::theme::{BORDER, FAILED, FAINT, FOREGROUND, INPUT_RADIUS, OVERLAY};
use gpui::{
    App, Context, Entity, EventEmitter, FocusHandle, Focusable, MouseButton, ScrollHandle,
    Subscription, Window, div, prelude::*, px, rgb,
};

use super::{
    CloseProjectCard, Dismissed, KEY_CONTEXT, NextInput, PreviousInput, WIDTH, ael_part,
    described_ael, directory, has_keyboard, header, input_box, label, other,
};
use crate::ui::card;
use crate::ui::controls::button::{INPUT_HEIGHT, Kind, button};
use crate::ui::controls::switch::switch;
use crate::ui::depth::Stand as _;
use crate::ui::input::{LineInput, Submitted};
use crate::vim::Move;
use crate::vim::hints::Hinted as _;

/// The human asked for the project to be made, as this says.
pub struct Make(pub Draft);

pub struct NewProjectCard {
    /// Where the project's folder is made: the projects of Cox's home.
    projects: PathBuf,
    /// The folders of the projects the window lists, one of which may
    /// not be there, and still has its name.
    listed: Vec<PathBuf>,
    /// The input of the project's name.
    name: Entity<LineInput>,
    /// The input of what the project is.
    about: Entity<LineInput>,
    /// The input of its first directory's name, or a Git repository's URL.
    directory: Entity<LineInput>,
    /// Where it is to keep the AEL of its repositories.
    ael: Placement,
    scroll: ScrollHandle,
    /// What hears Enter in each input, and what is typed in two of them.
    _heard: [Subscription; 5],
}

impl NewProjectCard {
    /// The card of a project to make in `projects`, beside the projects
    /// in the folders `listed`.
    pub fn new(
        projects: PathBuf,
        listed: Vec<PathBuf>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let name = cx.new(|cx| {
            let mut input = LineInput::new(cx);
            input.set_placeholder("The project's name, or none yet", cx);
            input
        });
        let about = cx.new(|cx| {
            let mut input = LineInput::wrapping(cx);
            input.set_placeholder("What the project is, in a sentence or two", cx);
            input
        });
        let directory = cx.new(|cx| {
            let mut input = LineInput::new(cx);
            input.set_placeholder("A directory's name, or a Git repository's URL", cx);
            input
        });
        let submitted = [&name, &about, &directory]
            .map(|input| cx.subscribe_in(input, window, |card, _, Submitted, _, cx| card.make(cx)));
        // What the card says of the name follows it as it is typed, as
        // what it says of the directory does.
        let typed = [&name, &directory].map(|input| cx.observe(input, |_, _, cx| cx.notify()));
        let [named, told, given] = submitted;
        let [name_typed, directory_typed] = typed;
        Self {
            projects,
            listed,
            name,
            about,
            directory,
            ael: Placement::default(),
            scroll: ScrollHandle::new(),
            _heard: [named, told, given, name_typed, directory_typed],
        }
    }

    /// The input of the project's name.
    #[must_use]
    pub fn name_input(&self) -> &Entity<LineInput> {
        &self.name
    }

    /// The input of what the project is.
    #[must_use]
    pub fn about_input(&self) -> &Entity<LineInput> {
        &self.about
    }

    /// The input of its first directory's name, or a Git repository's URL.
    #[must_use]
    pub fn directory_input(&self) -> &Entity<LineInput> {
        &self.directory
    }

    /// Why no project can have the name typed, if none can: a name left
    /// blank is one a project can have, with nothing set yet.
    fn why_not_named(&self, cx: &App) -> Option<&'static str> {
        let typed = self.name.read(cx).text().trim();
        if typed.is_empty() {
            return None;
        }
        if let Some(why) = cox_core::folder::why_not_named(typed) {
            return Some(why);
        }
        let folder = self.projects.join(typed);
        (folder.exists() || self.listed.contains(&folder))
            .then_some("There is a folder of that name there already.")
    }

    /// Why no directory can be made of what is typed of it, if none can:
    /// left blank, the project is made with none.
    fn why_no_directory(&self, cx: &App) -> Option<&'static str> {
        let typed = self.directory.read(cx).text().trim();
        if typed.is_empty() {
            return None;
        }
        if directory::is_url(typed) {
            return directory::name_of(typed)
                .is_none()
                .then_some("Cox cannot tell the repository's name from that.");
        }
        directory::why_not_named(typed)
    }

    /// The project to make, as the human typed it, while one can be made
    /// so.
    #[must_use]
    pub fn draft(&self, cx: &App) -> Option<Draft> {
        if self.why_not_named(cx).is_some() || self.why_no_directory(cx).is_some() {
            return None;
        }
        let typed = |input: &Entity<LineInput>| {
            Some(input.read(cx).text().trim())
                .filter(|typed| !typed.is_empty())
                .map(str::to_owned)
        };
        Some(Draft {
            name: typed(&self.name),
            about: typed(&self.about),
            directory: typed(&self.directory),
            ael: self.ael,
        })
    }

    /// Gives the keyboard to the input `by` after the one that has it,
    /// around from the last to the first.
    fn step(&self, by: usize, window: &mut Window, cx: &App) {
        let inputs = [&self.name, &self.about, &self.directory];
        let keyboard = window.focused(cx);
        let at = inputs
            .iter()
            .position(|input| has_keyboard(input, keyboard.as_ref(), cx))
            .unwrap_or(inputs.len() - by);
        window.focus(&inputs[(at + by) % inputs.len()].focus_handle(cx));
    }

    /// Asks for the project to be made, if it can be made as typed.
    fn make(&mut self, cx: &mut Context<Self>) {
        if let Some(draft) = self.draft(cx) {
            cx.emit(Make(draft));
        }
    }

    /// What the card shows, a line each, for `cox --inspect state`.
    #[must_use]
    pub fn described(&self, cx: &App) -> Vec<String> {
        let why = |why: Option<&str>| why.map_or_default(|why| format!(": {why}"));
        vec![
            "New project card".to_owned(),
            format!(
                "Name input holding {:?}{}",
                self.name.read(cx).text(),
                why(self.why_not_named(cx))
            ),
            format!("About input holding {:?}", self.about.read(cx).text()),
            format!(
                "Directory input holding {:?}{}",
                self.directory.read(cx).text(),
                why(self.why_no_directory(cx))
            ),
            described_ael(self.ael),
        ]
    }

    /// The input of the project's name, under its heading, with what it
    /// does.
    fn render_name(&self, keyboard: Option<&FocusHandle>, cx: &App) -> impl IntoElement + use<> {
        let (said, color) = self.why_not_named(cx).map_or(
            (
                "The project's folder is named so too. With no name, the project is made with \
                 nothing set yet, as untitled-1, for you and its agent to name once it is \
                 clear what it is to be.",
                FAINT,
            ),
            |why| (why, FAILED),
        );
        div()
            .mb_3()
            .flex()
            .flex_col()
            .gap_2()
            .child(label("NAME"))
            .child(input_box(
                "new-project-name-input",
                &self.name,
                keyboard,
                cx,
            ))
            .child(div().text_size(px(12.)).text_color(rgb(color)).child(said))
    }

    /// The input of what the project is, under its name, with what it
    /// does.
    fn render_about(&self, keyboard: Option<&FocusHandle>, cx: &App) -> impl IntoElement + use<> {
        let focused = has_keyboard(&self.about, keyboard, cx);
        div()
            .mb_3()
            .flex()
            .flex_col()
            .gap_2()
            .child(label("ABOUT"))
            .child(
                div()
                    .debug_selector(|| "new-project-about-input".to_owned())
                    .min_h(px(INPUT_HEIGHT))
                    .px_2()
                    .py(px(7.))
                    .sink(focused)
                    .rounded(px(INPUT_RADIUS))
                    .text_size(px(13.))
                    .text_color(rgb(FOREGROUND))
                    .child(self.about.clone()),
            )
            .child(div().text_size(px(12.)).text_color(rgb(FAINT)).child(
                "Each chat's agent in the project is told it first, as its session starts. \
                 Shift+Enter starts a new line.",
            ))
    }

    /// The input of the project's first directory, with what it does.
    fn render_directory(
        &self,
        keyboard: Option<&FocusHandle>,
        cx: &App,
    ) -> impl IntoElement + use<> {
        let (said, color) = self.why_no_directory(cx).map_or(
            (
                "Where the project's agents work: a directory of that name, or one the Git \
                 repository a URL names is cloned into, which the project's card makes once \
                 the project is there, and says how it went. Its icon and its other \
                 directories are set there too, from Edit project… on the rail.",
                FAINT,
            ),
            |why| (why, FAILED),
        );
        div()
            .mb_3()
            .flex()
            .flex_col()
            .gap_2()
            .child(label("DIRECTORY"))
            .child(input_box(
                "new-project-directory-input",
                &self.directory,
                keyboard,
                cx,
            ))
            .child(div().text_size(px(12.)).text_color(rgb(color)).child(said))
    }

    /// The switch of where the project is to keep the AEL of its
    /// repositories.
    fn render_ael(&self, cx: &Context<Self>) -> impl IntoElement + use<> {
        ael_part(
            self.ael,
            None,
            switch("new-project-ael-switch", self.ael == Placement::Repository).on_hint_click(
                cx.listener(|card, _, _, cx| {
                    card.ael = other(card.ael);
                    cx.notify();
                }),
            ),
        )
    }

    /// The foot of the card: what closing it does, and the button that
    /// makes the project.
    fn render_foot(cx: &mut Context<Self>) -> impl IntoElement + use<> {
        div()
            .px(px(22.))
            .py(px(14.))
            .flex()
            .items_center()
            .gap_3()
            .border_t_1()
            .border_color(rgb(BORDER))
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .text_size(px(12.))
                    .text_color(rgb(FAINT))
                    .child(
                        "Enter makes the project, and Tab goes to the next input. Escape closes \
                         the card, with none made.",
                    ),
            )
            .child(
                button("new-project-create", "Create", Kind::Primary)
                    .on_hint_click(cx.listener(|card, _, _, cx| card.make(cx))),
            )
    }
}

impl EventEmitter<Make> for NewProjectCard {}
impl EventEmitter<Dismissed> for NewProjectCard {}

impl Focusable for NewProjectCard {
    /// The input that has the keyboard as the card opens: the name's.
    fn focus_handle(&self, cx: &App) -> FocusHandle {
        self.name.focus_handle(cx)
    }
}

impl Render for NewProjectCard {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let keyboard = window.focused(cx);
        card()
            .id("new-project-card")
            .debug_selector(|| "new-project-card".to_owned())
            .key_context(KEY_CONTEXT)
            .occlude()
            .w(px(WIDTH))
            .max_w_full()
            .max_h_full()
            .flex()
            .flex_col()
            .stand(OVERLAY)
            // A click on the card stays there, not closing it.
            .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
            .on_action(cx.listener(|_, _: &CloseProjectCard, _, cx| cx.emit(Dismissed)))
            .on_action(cx.listener(|card, _: &NextInput, window, cx| card.step(1, window, cx)))
            .on_action(cx.listener(|card, _: &PreviousInput, window, cx| {
                card.step(2, window, cx);
            }))
            .on_action(cx.listener(|card, motion: &Move, window, cx| {
                motion.scroll(&card.scroll, window.line_height());
                cx.notify();
            }))
            .child(header(
                "New project".to_owned(),
                cx.listener(|_, _, _, cx| cx.emit(Dismissed)),
            ))
            .child(
                div()
                    .id("new-project-card-body")
                    .flex_1()
                    .min_h_0()
                    .overflow_y_scroll()
                    .track_scroll(&self.scroll)
                    .px(px(22.))
                    .pt(px(18.))
                    .pb(px(10.))
                    .flex()
                    .flex_col()
                    .gap_2()
                    .child(self.render_name(keyboard.as_ref(), cx))
                    .child(self.render_about(keyboard.as_ref(), cx))
                    .child(self.render_directory(keyboard.as_ref(), cx))
                    .child(self.render_ael(cx)),
            )
            .child(Self::render_foot(cx))
    }
}
