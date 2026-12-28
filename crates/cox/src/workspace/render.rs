//! How the window draws itself: the rail, the stage and the panel side by
//! side, and the settings or a project's card over them.

use gpui::{App, Context, Div, Focusable as _, Window, div, prelude::*, px, rgb};

use super::handing;
use super::overlays::Overlays;
use super::roster::Roster;
use super::vim::Vim;
use super::{NewChat, NewProject, NextChat, PreviousChat, RAIL_WIDTH, ToggleChat, Workspace};
use crate::chat::region::{self, AddRegionToChat};
use crate::float::ToggleStanding;
use crate::settings::view::OpenSettings;
use crate::stage::{NewPage, NewTerminal, OpenFile, Stage};
use crate::vim::hints;
use crate::workspace::widths::{self, Room};
use coxd::reading::theme::{
    ASKING, ASKING_EDGE, ASKING_GROUND, FOREGROUND, GAP, GROUND, TEXT_BODY, UI_FONT,
};

impl Workspace {}

impl Workspace {
    /// Tells the parts the room the window has for them now (see
    /// [`crate::workspace::widths`]).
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
                crate::stage::files::tree::WIDTH
            } else {
                0.
            },
        };
        widths::measure(room, cx);
    }
}

impl Render for Workspace {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let started = std::time::Instant::now();
        // Last, so that it is painted once the rest is.
        self.render_parts(window, cx)
            .children(crate::app::telemetry::drawn(started))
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
        self.overlays.tell_over(cx);
        let (waits, settings) = (self.waits_open(), self.overlays.settings().is_some());
        let rail = self.rail.render(&self.roster, waits, settings, window, cx);
        let float = self.float.render(
            self.beside_float(),
            &|chat| self.key_of_kept(chat.number()),
            window,
            cx,
        );
        let stage = self.staging.render(&self.roster, window, cx).child(float);
        let between = self.panel.render_handle(cx);
        let chat = self.panel.render_in(&self.roster, window, cx);
        let root = div()
            .track_focus(&self.focus_handle)
            .key_context("Workspace")
            // GPUI still hands a key an interceptor stopped to the first key
            // listener on the focus path. This empty one is first, so the
            // conversation's, which answers the agent's options, never sees it.
            .capture_key_down(|_, _, _| {});
        on_actions(root, cx)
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
            .children(render_unkept(&self.roster))
            .children(self.panel.render_menu(&self.roster, cx))
            .children(self.rail.render_menu(&self.roster, cx))
            .children(self.rail.render_archived(&self.roster, cx))
            .children(self.waits.render(&self.roster, window, cx))
            .children(self.overlays.render_project_card(cx))
            .children(self.overlays.render_settings(cx))
            .children(self.region.render(cx))
            .children(
                cx.try_global::<crate::ui::text::translation::Shown>()
                    .and_then(|shown| shown.0.clone()),
            )
            .child(self.vim.line().clone())
            .children(hints::overlay(window))
    }
}

/// The strip along the window's foot that says nothing of the chats
/// is kept, and why, for as long as coxd runs so: no one closes it,
/// since what they do meanwhile is lost with coxd.
fn render_unkept(roster: &Roster) -> Option<impl IntoElement + use<>> {
    let why = roster.unkept.as_ref()?;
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

/// Has `root`, the window's, do what the window's actions ask.
fn on_actions(root: Div, cx: &mut Context<Workspace>) -> Div {
    root.on_action(cx.listener(|workspace, _: &NewChat, window, cx| {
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
        if let Some(chat) = handing::to(workspace, window, cx) {
            workspace.region.lay(chat, window, cx);
        }
    }))
    .on_action(cx.listener(|workspace, _: &ToggleStanding, window, cx| {
        let otherwise = workspace.focus_handle(cx);
        workspace.float.toggle(&otherwise, window, cx);
    }))
    .on_action(cx.listener(Vim::act))
    .on_action(cx.listener(Vim::open_line))
    .on_action(cx.listener(Vim::run))
}
