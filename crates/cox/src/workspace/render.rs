//! How the window draws itself: the rail, the stage and the panel side by
//! side, and the settings or a project's card over them.

use gpui::{App, Context, Div, Focusable as _, Window, div, prelude::*, px, rgb};

use super::overlays::Overlays;
use super::panel::Panel;
use super::vim::Vim;
use super::{NewChat, NewProject, NextChat, PreviousChat, RAIL_WIDTH, ToggleChat, Workspace};
use crate::chat::region::{self, AddRegionToChat};
use crate::float::ToggleStanding;
use crate::settings::view::OpenSettings;
use crate::stage::{NewPage, NewTerminal, OpenFile, Stage};
use crate::ui::{card, keys_edge};
use crate::vim::Region;
use crate::vim::hints;
use crate::widths::{self, Boundary, Room};
use coxd::theme::{
    ASKING, ASKING_EDGE, ASKING_GROUND, FOREGROUND, GAP, GROUND, TEXT_BODY, UI_FONT,
};

impl Workspace {
    /// The stage of the chat shown, or an empty card until it has one.
    fn render_stage(&self, window: &Window, cx: &mut Context<Self>) -> Div {
        card()
            .track_focus(&self.stage_card)
            .relative()
            .flex_1()
            .min_w_0()
            .h_full()
            .map(|card| match self.staging.centered(&self.roster) {
                Some(stage) => card
                    .debug_selector(|| "stage-panel".to_owned())
                    .child(stage.view.clone()),
                None => card,
            })
            // Round the column of tabs instead, while it has the keyboard.
            .children(
                keys_edge(&self.stage_card, window, cx)
                    .filter(|_| Region::of(&window.context_stack()) != Region::Tabs),
            )
            .child(self.float.render(
                self.beside_float(),
                &|chat| self.key_of_kept(chat.number()),
                window,
                cx,
            ))
    }
}

impl Workspace {
    fn toggle_standing(&mut self, _: &ToggleStanding, window: &mut Window, cx: &mut Context<Self>) {
        self.toggle_float(window, cx);
    }
}

impl Workspace {
    /// Tells the parts the room the window has for them now (see
    /// [`crate::widths`]).
    fn measure(&self, window: &Window, cx: &mut App) {
        let beside = self
            .staging
            .centered(&self.roster)
            .is_some_and(|stage| (stage.shows_files)(cx));
        let room = Room {
            row: f32::from(window.viewport_size().width) - RAIL_WIDTH - GAP,
            chat_folded: self.is_folded(),
            column_folded: crate::stage::tabs_folded(cx),
            beside: if beside {
                crate::stage::tree::WIDTH
            } else {
                0.
            },
        };
        widths::measure(room, cx);
    }
}

impl Workspace {
    /// What is between the stage's card and the chat's, where the gap
    /// is: the handle that moves their boundary, or the gap alone beside
    /// the panel folded.
    fn render_between(&self, cx: &App) -> gpui::AnyElement {
        if self.is_folded() {
            div().flex_shrink_0().w(px(GAP)).into_any_element()
        } else {
            widths::handle(Boundary::Chat, cx).into_any_element()
        }
    }
}

impl Workspace {
    /// The panel of the chat shown, or what it is folded to.
    fn render_chat(&self, window: &Window, cx: &mut Context<Self>) -> gpui::AnyElement {
        if self.is_folded() {
            Panel::render_folded(&self.roster, cx).into_any_element()
        } else {
            self.panel
                .render(&self.roster, window, cx)
                .into_any_element()
        }
    }
}

impl Workspace {
    /// The strip along the window's foot that says nothing of the chats
    /// is kept, and why, for as long as coxd runs so: no one closes it,
    /// since what they do meanwhile is lost with coxd.
    fn render_unkept(&self) -> Option<impl IntoElement + use<>> {
        let why = self.roster.unkept.as_ref()?;
        Some(
            div()
                .debug_selector(|| "unkept".to_owned())
                .flex_shrink_0()
                .px(px(GAP * 1.5))
                .py(px(GAP * 0.6))
                .bg(rgb(ASKING_GROUND))
                .border_t_1()
                .border_color(rgb(ASKING_EDGE))
                .text_size(px(TEXT_BODY))
                .text_color(rgb(ASKING))
                .child(format!(
                    "Nothing is saved, and the chats of this run are lost when coxd stops: {why}"
                )),
        )
    }
}

impl Render for Workspace {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let started = std::time::Instant::now();
        // Last, so that it is painted once the rest is.
        self.render_parts(window, cx)
            .children(crate::telemetry::drawn(started))
    }
}

impl Workspace {
    /// The window's parts, and what lies over them.
    fn render_parts(&mut self, window: &mut Window, cx: &mut Context<Self>) -> gpui::Div {
        // The parts mark again where they are drawn, for a region dragged.
        region::forget_marks();
        hints::forget_marks(window);
        self.rail.keep_moving(&self.roster, cx);
        self.measure(window, cx);
        let (waits, settings) = (self.waits_open(), self.overlays.settings().is_some());
        let rail = self.rail.render(&self.roster, waits, settings, window, cx);
        let stage = self.render_stage(window, cx);
        let between = self.render_between(cx);
        let chat = self.render_chat(window, cx);
        div()
            .track_focus(&self.focus_handle)
            .key_context("Workspace")
            // GPUI still hands a key an interceptor stopped to the first key
            // listener on the focus path. This empty one is first, so the
            // conversation's, which answers the agent's options, never sees it.
            .capture_key_down(|_, _, _| {})
            .on_action(cx.listener(|workspace, _: &NewChat, window, cx| {
                workspace.open(None, window, cx);
            }))
            .on_action(cx.listener(|workspace, _: &NewProject, window, cx| {
                Overlays::new_project(workspace, window, cx);
            }))
            .on_action(cx.listener(|workspace, _: &OpenSettings, window, cx| {
                Overlays::open_settings(workspace, window, cx);
            }))
            .on_action(cx.listener(|workspace, _: &NextChat, window, cx| {
                workspace.step(1, window, cx);
            }))
            .on_action(cx.listener(|workspace, _: &PreviousChat, window, cx| {
                workspace.step(-1, window, cx);
            }))
            .on_action(cx.listener(|workspace, _: &NewPage, window, cx| {
                workspace
                    .staging
                    .on_centered(&workspace.roster, window, cx, Stage::new_tab);
            }))
            .on_action(cx.listener(|workspace, _: &NewTerminal, window, cx| {
                workspace
                    .staging
                    .on_centered(&workspace.roster, window, cx, Stage::new_terminal);
            }))
            .on_action(cx.listener(|workspace, _: &ToggleChat, window, cx| {
                workspace.panel.fold(!workspace.is_folded(), cx);
                window.focus(&workspace.focus_handle(cx));
            }))
            .on_action(cx.listener(|workspace, _: &OpenFile, window, cx| {
                workspace
                    .staging
                    .on_centered(&workspace.roster, window, cx, Stage::new_files);
            }))
            .on_action(cx.listener(|workspace, _: &AddRegionToChat, window, cx| {
                if let Some(chat) = workspace.handed_to(window, cx) {
                    workspace.region.lay(chat, window, cx);
                }
            }))
            .on_action(cx.listener(Self::toggle_standing))
            .on_action(cx.listener(Vim::act))
            .on_action(cx.listener(Vim::open_line))
            .on_action(cx.listener(Vim::run))
            .relative()
            .size_full()
            .flex()
            .flex_col()
            .bg(rgb(GROUND))
            .text_color(rgb(FOREGROUND))
            .font_family(UI_FONT)
            .text_size(px(14.))
            .child(
                div()
                    .flex_1()
                    .min_h_0()
                    .flex()
                    .child(rail)
                    // The stage, and the chat at its right, as cards on the
                    // ground the rail is on.
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .h_full()
                            .flex()
                            .py(px(GAP))
                            .pr(px(GAP))
                            .child(stage)
                            .child(between)
                            .child(chat),
                    ),
            )
            .children(self.render_unkept())
            .children(self.panel.render_menu(&self.roster, cx))
            .children(self.rail.render_menu(&self.roster, cx))
            .children(self.rail.render_archived(&self.roster, cx))
            .children(self.waits.render(&self.roster, window, cx))
            .children(self.overlays.render_project_card(cx))
            .children(self.overlays.render_settings(cx))
            .children(self.region.render(cx))
            .children(
                cx.try_global::<crate::ui::translation::Shown>()
                    .and_then(|shown| shown.0.clone()),
            )
            .child(self.vim.line().clone())
            .children(hints::overlay(window))
    }
}
