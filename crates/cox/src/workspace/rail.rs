//! The rail of projects down the window's left side, its buttons and
//! badges, and the menu of a project on it, under the bell that counts
//! what waits for the human.

pub(super) mod at_work;
pub(super) mod waits;

use crate::ui::depth::{self};
use coxd::reading::theme::{CONTROL, PANE};
use gpui::rgba;
use gpui::{
    Context, Div, FontWeight, MouseButton, MouseDownEvent, PathPromptOptions, Pixels, Point,
    SharedString, Stateful, Svg, Window, anchored, deferred, div, img, prelude::*, px, rgb, svg,
};

use self::at_work::{Activity, GAP, STEP, STEPS, arc_path, reduce_motion};
use self::waits::Waits;
use super::overlays::Overlays;
use super::overlays::project_card::Drawing;
use super::restarting;
use super::roster::Roster;
use super::{PROJECT_RADIUS, PROJECT_SIZE, Project, RAIL, RAIL_WIDTH, Workspace, icon_of};
use crate::ui::icons::{Icon, app_icon, icon};
use crate::ui::text::ellipsis::ellipsis;
use crate::ui::{keys_edge, tip};
use crate::vim::hints::Hinted as _;
use crate::vim::hints::{self, Part};
use crate::vim::picker::Picker;
use cox_core::store::ProjectId;
use coxd::chats::needs::Needs;
use coxd::host::paths::shortened;
use coxd::reading::theme;
use coxd::reading::theme::{
    ACCENT, ACCENT_GROUND, ASKING, BORDER_STRONG, FAINT, FOREGROUND, GROUND, HOVER, LINK, SELECTED,
};
use std::collections::{HashMap, HashSet};

/// The rail of projects down the window's left side: the menus open on
/// it, the icons an agent draws for its projects, and the arcs that run
/// around those at work.
pub(super) struct Rail {
    /// The menu of the right button, where it opened in the window, for
    /// the project at an index among the projects.
    menu: Option<(Point<Pixels>, usize)>,
    /// The project of the menu whose "Delete project…" was clicked once,
    /// which a second click deletes, by its index among the projects.
    deleting: Option<usize>,
    /// The menu of the projects put away, where it opened in the window,
    /// while it is open.
    archived: Option<Point<Pixels>>,
    /// The projects an agent draws an icon for now, by how they are kept.
    drawing: HashSet<ProjectId>,
    /// Why the agent drew no icon for a project, the last time it was
    /// asked, until it is asked again.
    not_drawn: HashMap<ProjectId, String>,
    /// Whether the arcs of the projects at work move, and the step they
    /// are at (see [`self::at_work`]).
    moving: bool,
    step: u16,
    /// The project Vim's keys select along the rail.
    pub(super) picker: Picker,
}

impl Rail {
    /// The rail with no menu open, and nothing drawn.
    pub(super) fn new(cx: &mut Context<Workspace>) -> Self {
        Self {
            menu: None,
            deleting: None,
            archived: None,
            drawing: HashSet::new(),
            not_drawn: HashMap::new(),
            moving: false,
            step: 0,
            picker: Picker::new(cx),
        }
    }

    /// The index of the project Vim's keys select on the rail, among
    /// the projects of `roster`.
    pub(super) fn picked(&self, roster: &Roster) -> Option<usize> {
        let rows = roster.rail_rows();
        rows.get(self.picker.at.min(rows.len().checked_sub(1)?))
            .copied()
    }

    /// Closes the menu of a project.
    pub(super) fn close_menu(&mut self) {
        self.menu = None;
    }

    /// Closes the menu of the projects put away.
    pub(super) fn close_archived(&mut self) {
        self.archived = None;
    }

    /// Closes the menu of a project once `roster` no longer has the
    /// project it is of.
    pub(super) fn follow(&mut self, roster: &Roster) {
        self.menu = self.menu.filter(|(_, index)| {
            roster
                .projects
                .get(*index)
                .is_some_and(|project| project.id.is_some())
        });
    }

    /// Whether "Delete project…" was clicked for the project at `index`
    /// before, so that this click deletes it: the first one is kept, and
    /// deletes nothing.
    pub(super) fn deletes(&mut self, index: usize) -> bool {
        if self.deleting == Some(index) {
            return true;
        }
        self.deleting = Some(index);
        false
    }

    /// Closes the menu of the project that is deleted.
    pub(super) fn deleted(&mut self) {
        self.menu = None;
        self.deleting = None;
    }

    /// Whether an agent draws the project kept as `id` an icon, as its
    /// card says: it can when the window is `able` to ask one.
    pub(super) fn drawing(&self, id: Option<ProjectId>, able: bool) -> Drawing {
        match id {
            _ if !able => Drawing::Unable,
            Some(id) if self.drawing.contains(&id) => Drawing::Now,
            Some(id) => self
                .not_drawn
                .get(&id)
                .map_or(Drawing::Ready, |why| Drawing::NotDrawn(why.clone())),
            None => Drawing::Unable,
        }
    }

    /// The rail, with the edge that marks it while Vim's keys select
    /// along it (see [`Self::render_buttons`]).
    pub(super) fn render(
        &self,
        roster: &Roster,
        waits_open: bool,
        settings_open: bool,
        window: &Window,
        cx: &mut Context<Workspace>,
    ) -> Div {
        div()
            .relative()
            .h_full()
            .flex_shrink_0()
            .child(hints::part(Part::Rail))
            .child(self.render_buttons(roster, waits_open, settings_open, window, cx))
            .children(keys_edge(&self.picker.focus, window, cx).map(|edge| {
                // The rail is not a card: its edge is drawn as far in as
                // the cards are from the window's edges.
                edge.top(px(theme::GAP))
                    .bottom(px(theme::GAP))
                    .left(px(theme::GAP))
                    .right(px(theme::GAP))
                    .rounded(px(theme::CARD_RADIUS))
            }))
    }

    /// The rail down the window's left side: at its head the bell that
    /// counts what waits for the human, then a button for each project,
    /// which chooses it, marked when it is the one chosen, counting its
    /// chats that wait for the human, and with an arc running around it
    /// while one of them is at work (see [`self::at_work`]), and at its
    /// foot the button that restarts Cox, while something waits for a
    /// restart (see [`super::restarting`]), the button that opens a
    /// folder, and the gear that opens the settings.
    ///
    /// The bell is lit while the list of what waits is open, as
    /// `waits_open` says, and the gear while the settings are.
    fn render_buttons(
        &self,
        roster: &Roster,
        waits_open: bool,
        settings_open: bool,
        window: &Window,
        cx: &mut Context<Workspace>,
    ) -> impl IntoElement {
        // Cox's own, a place of its own rather than a project, stands apart
        // from the projects under it, past a line.
        // A project put away, or deleted, is off the rail.
        let shown = roster
            .projects
            .iter()
            .enumerate()
            .filter(|(_, project)| !project.archived && !project.deleted);
        let picked = self.picker.picked(shown.clone().count(), window);
        let projects = shown
            .enumerate()
            .flat_map(|(row, (index, project))| {
                let apart = project.id.is_none().then(|| {
                    div()
                        .flex_shrink_0()
                        .w(px(PROJECT_SIZE * 0.6))
                        .h(px(1.))
                        .bg(rgb(BORDER_STRONG))
                        .into_any_element()
                });
                let button = self
                    .render_project(roster, index, project, cx)
                    .when(picked == Some(row), |button| {
                        button.child(crate::ui::picked(PROJECT_RADIUS))
                    });
                std::iter::once(button.into_any_element()).chain(apart)
            })
            .collect::<Vec<_>>();
        div()
            .id("projects")
            // With Vim's keys only: a click would take the keyboard here.
            .when(crate::vim::mode(cx).is_some(), |rail| {
                rail.track_focus(&self.picker.focus).key_context(RAIL)
            })
            .w(px(RAIL_WIDTH))
            .h_full()
            .flex_shrink_0()
            .flex()
            .flex_col()
            .items_center()
            .gap(px(14.))
            .py(px(16.))
            .overflow_y_scroll()
            .child(Self::render_waits_button(roster, waits_open, cx))
            .children(projects)
            .child(div().flex_1())
            .children(restarting::render_button(cx))
            .children(self.render_archived_button(roster, cx))
            .child(
                div()
                    .id("new-project")
                    .debug_selector(|| "new-project".to_owned())
                    .flex_shrink_0()
                    .size(px(PROJECT_SIZE))
                    .flex()
                    .items_center()
                    .justify_center()
                    .rounded(px(PROJECT_RADIUS))
                    .border_1()
                    .border_dashed()
                    .border_color(rgb(BORDER_STRONG))
                    .text_color(rgb(FAINT))
                    .text_size(px(18.))
                    .cursor_pointer()
                    .hover(|style| style.bg(rgb(HOVER)).text_color(rgb(FOREGROUND)))
                    .tooltip(tip("New project"))
                    .child(icon(Icon::Plus, 16., FAINT))
                    .on_hint_click(cx.listener(|workspace, _, window, cx| {
                        Overlays::new_project(workspace, window, cx);
                    })),
            )
            .child(Self::render_settings_button(settings_open, cx))
    }

    /// The bell at the head of the rail, which counts the chats of every
    /// project that need the human, but the one shown, in amber when
    /// one of them asks, and opens the list of them (see
    /// [`self::waits`]); faint, with nothing to open, while none waits.
    fn render_waits_button(
        roster: &Roster,
        open: bool,
        cx: &mut Context<Workspace>,
    ) -> impl IntoElement + use<> {
        let waits = roster.waits();
        let count = waits.len();
        let asks = waits.iter().any(|(_, needs)| *needs == Needs::Asks);
        let ink = if count > 0 { FOREGROUND } else { FAINT };
        div()
            .id("waits-button")
            .debug_selector(|| "waits-button".to_owned())
            .relative()
            .flex_shrink_0()
            .size(px(32.))
            .flex()
            .items_center()
            .justify_center()
            .rounded(px(10.))
            .when(open, |button| button.bg(rgb(SELECTED)))
            .when(count > 0, |button| {
                button
                    .cursor_pointer()
                    .hover(|style| style.bg(rgb(HOVER)))
                    .on_hint_click(cx.listener(|workspace, _, window, cx| {
                        Waits::open(workspace, window, cx);
                    }))
            })
            // Not over the list, while that is open.
            .when(!open, |button| {
                button.tooltip(tip(match count {
                    0 => "Nothing waits for you".to_owned(),
                    1 => "A chat waits for you".to_owned(),
                    _ => format!("{count} chats wait for you"),
                }))
            })
            .child(icon(Icon::Bell, 18., ink))
            .when(count > 0, |button| {
                button.child(
                    badge(
                        if asks { ASKING } else { ACCENT },
                        px(10.),
                        count.to_string(),
                    )
                    .debug_selector(|| "waits-count".to_owned())
                    .top(px(-6.))
                    .right(px(-8.)),
                )
            })
    }

    /// The button at the foot of the rail that opens the menu of the
    /// projects put away, while there are any, lit while it is open.
    fn render_archived_button(
        &self,
        roster: &Roster,
        cx: &mut Context<Workspace>,
    ) -> Option<impl IntoElement + use<>> {
        let count = roster
            .projects
            .iter()
            .filter(|project| project.archived && !project.deleted)
            .count();
        if count == 0 {
            return None;
        }
        let open = self.archived.is_some();
        let ink = if open { FOREGROUND } else { FAINT };
        Some(
            div()
                .id("archived-projects")
                .debug_selector(|| "archived-projects".to_owned())
                .flex_shrink_0()
                .size(px(32.))
                .flex()
                .items_center()
                .justify_center()
                .rounded(px(10.))
                .cursor_pointer()
                .when(open, |button| button.bg(rgb(SELECTED)))
                .hover(|style| style.bg(rgb(HOVER)))
                // Not over its menu, while that is open.
                .when(!open, |button| {
                    button.tooltip(tip(format!("Archived projects ({count})")))
                })
                .child(icon(Icon::Inbox, 18., ink))
                .on_hint_mouse_down(cx.listener(|workspace, event: &MouseDownEvent, _, cx| {
                    workspace.rail.archived = match workspace.rail.archived {
                        Some(_) => None,
                        None => Some(event.position),
                    };
                    cx.stop_propagation();
                    cx.notify();
                })),
        )
    }

    /// The menu of the projects put away, if it is open: a click on one
    /// brings it back to the rail, and chooses it.
    pub(super) fn render_archived(
        &self,
        roster: &Roster,
        cx: &mut Context<Workspace>,
    ) -> Option<impl IntoElement + use<>> {
        let at = self.archived?;
        let rows = roster
            .projects
            .iter()
            .enumerate()
            .filter(|(_, project)| project.archived && !project.deleted)
            .map(|(index, project)| {
                crate::ui::controls::menu::item(
                    ("archived-project", index),
                    project.name.clone(),
                    "",
                )
                .tooltip(tip(format!(
                    "{}\nBring it back to the rail",
                    shortened(&project.folder)
                )))
                .on_hint_click(cx.listener(move |workspace, _, window, cx| {
                    workspace.archive_project(index, false, window, cx);
                }))
            });
        let menu = crate::ui::controls::menu::menu()
            .min_w(px(160.))
            .on_mouse_down_out(cx.listener(|workspace, _, _, cx| {
                workspace.rail.archived = None;
                cx.notify();
            }))
            .children(rows);
        // It opens upward, from the foot of the rail.
        Some(
            deferred(
                anchored()
                    .anchor(gpui::Corner::BottomLeft)
                    .position(at)
                    .child(menu),
            )
            .with_priority(2),
        )
    }

    /// The gear at the foot of the rail, which opens the settings, lit
    /// while they are open.
    fn render_settings_button(open: bool, cx: &mut Context<Workspace>) -> impl IntoElement + use<> {
        let key = if cfg!(target_os = "macos") {
            "⌘,"
        } else {
            "Ctrl+,"
        };
        let ink = if open { FOREGROUND } else { FAINT };
        div()
            .id("open-settings")
            .debug_selector(|| "open-settings".to_owned())
            .flex_shrink_0()
            .size(px(32.))
            .flex()
            .items_center()
            .justify_center()
            .rounded(px(10.))
            .cursor_pointer()
            .when(open, |button| button.bg(rgb(SELECTED)))
            .hover(|style| style.bg(rgb(HOVER)))
            .tooltip(tip(format!("Settings ({key})")))
            .child(icon(Icon::Settings, 18., ink))
            .on_hint_click(cx.listener(|workspace, _, window, cx| {
                Overlays::open_settings(workspace, window, cx);
            }))
    }

    /// The button of the project at `index` on the rail: its icon, or a
    /// folder, in a square, and its name under it, or Cox's icon alone for
    /// Cox's own, with its folder where the mouse rests, after its name
    /// for Cox's own. The right button opens its menu, but on Cox's own.
    fn render_project(
        &self,
        roster: &Roster,
        index: usize,
        project: &Project,
        cx: &mut Context<Workspace>,
    ) -> Stateful<Div> {
        let chosen = roster.chosen == index;
        let needs: Vec<Needs> = roster
            .rings()
            .filter(|(chat, _)| chat.project == index)
            .map(|(_, needs)| needs)
            .collect();
        let asking = needs.contains(&Needs::Asks);
        let waiting = needs.len();
        let label = if chosen { LINK } else { FAINT };
        let folder = shortened(&project.folder);
        let home = project.id.is_none();
        let drawing = project.id.is_some_and(|id| self.drawing.contains(&id));
        div()
            .id(("project", index))
            .debug_selector(move || format!("project-{}", index + 1))
            .relative()
            .flex_shrink_0()
            .w(px(RAIL_WIDTH))
            .flex()
            .flex_col()
            .items_center()
            .gap(px(5.))
            .cursor_pointer()
            // Not over its menu, while that is open.
            .when(self.menu.is_none(), |button| {
                button.tooltip(tip(if home {
                    format!("{} ({folder})", project.name)
                } else if project.missing {
                    format!("{folder}\nThis folder is not there: Edit project… says where it went.")
                } else if drawing {
                    format!("{folder}\nAn agent draws its icon…")
                } else if let Some(why) = project.id.and_then(|id| self.not_drawn.get(&id)) {
                    format!("{folder}\nNo icon was drawn: {why}")
                } else {
                    folder
                }))
            })
            .on_hint_click(cx.listener(move |workspace, _, window, cx| {
                workspace.choose(index, window, cx);
            }))
            .when(!home, |button| {
                button.on_mouse_down(
                    MouseButton::Right,
                    cx.listener(move |workspace, event: &MouseDownEvent, _, cx| {
                        workspace.rail.menu = Some((event.position, index));
                        workspace.rail.deleting = None;
                        cx.notify();
                    }),
                )
            })
            .when(chosen, |button| {
                button.child(
                    div()
                        .absolute()
                        .left_0()
                        .top(px(10.))
                        .w(px(3.))
                        .h(px(22.))
                        .rounded_r(px(2.))
                        .bg(rgb(ACCENT)),
                )
            })
            // The badges are the square's siblings, not its children: gpui
            // paints a div's border over its children, and the square's
            // would cross them.
            .child(
                div()
                    .relative()
                    .size(px(PROJECT_SIZE))
                    .child(
                        div()
                            .size_full()
                            .flex()
                            .items_center()
                            .justify_center()
                            .map(|square| project_square(square, project, home, chosen, drawing)),
                    )
                    .children(self.arc(roster, index))
                    .when(waiting > 0, |square| {
                        square.child(waiting_badge(index, waiting, asking))
                    })
                    .when(project.missing, |square| square.child(missing_badge(index))),
            )
            .when(!home, |button| {
                button.child(
                    div()
                        .max_w(px(RAIL_WIDTH - 8.))
                        .overflow_hidden()
                        .text_size(px(11.))
                        .font_weight(FontWeight::MEDIUM)
                        .text_color(rgb(label))
                        .child(ellipsis(project.name.clone())),
                )
            })
    }

    /// The menu of the right button on a project of the rail, if it is
    /// open: to edit it, to put it away, and to delete it.
    pub(super) fn render_menu(
        &self,
        roster: &Roster,
        cx: &mut Context<Workspace>,
    ) -> Option<impl IntoElement + use<>> {
        let (at, index) = self.menu?;
        roster.projects.get(index)?;
        // Deleting takes a second click, so that one by mistake does not.
        let delete = match self.deleting {
            Some(deleting) if deleting == index && roster.project_at_work(index) => {
                "A chat of it is at work: delete it once the turn ends"
            }
            Some(deleting) if deleting == index => "Click again to move it to the Trash",
            _ => "Delete project…",
        };
        let item =
            |id: &'static str, label: &'static str| crate::ui::controls::menu::item(id, label, "");
        let menu = crate::ui::controls::menu::menu()
            .min_w(px(160.))
            .on_mouse_down_out(cx.listener(|workspace, _, _, cx| {
                workspace.rail.menu = None;
                cx.notify();
            }))
            .child(
                item("edit-project", "Edit project…").on_hint_click(cx.listener(
                    move |workspace, _, window, cx| workspace.open_project_card(index, window, cx),
                )),
            )
            .child(
                item("archive-project", "Archive project").on_hint_click(cx.listener(
                    move |workspace, _, window, cx| {
                        workspace.archive_project(index, true, window, cx);
                    },
                )),
            )
            .child(item("delete-project", delete).on_hint_click(cx.listener(
                move |workspace, _, window, cx| {
                    workspace.delete_project(index, window, cx);
                },
            )));
        Some(deferred(anchored().position(at).child(menu)).with_priority(2))
    }

    /// Moves the arcs on the rail a step at a time while a project on it
    /// is at work, unless they stand still, and stops once none is.
    pub(super) fn keep_moving(&mut self, roster: &Roster, cx: &mut Context<Workspace>) {
        if self.moving || reduce_motion() || !roster.rail_moves() {
            return;
        }
        self.moving = true;
        cx.spawn(async move |workspace, cx| {
            loop {
                cx.background_executor().timer(STEP).await;
                let moves = workspace.update(cx, |workspace, cx| {
                    workspace.rail.moving = workspace.roster.rail_moves();
                    if workspace.rail.moving {
                        workspace.rail.step = (workspace.rail.step + 1) % STEPS;
                        cx.notify();
                    }
                    workspace.rail.moving
                });
                if !matches!(moves, Ok(true)) {
                    break;
                }
            }
        })
        .detach();
    }

    /// The arc around the square of a project at work, at the step the
    /// rail is at, or `None` for a project not at work.
    fn arc(&self, roster: &Roster, index: usize) -> Option<Svg> {
        (roster.activity(index) == Activity::AtWork).then(|| {
            svg()
                .path(arc_path(self.step))
                .absolute()
                .top(px(-GAP))
                .left(px(-GAP))
                .size(px(PROJECT_SIZE + 2. * GAP))
                .text_color(rgb(ACCENT))
        })
    }

    /// Asks the human for a picture, and makes it the icon of the project
    /// at `index` (see [`coxd::project::project_icon`]).
    pub(super) fn choose_icon(
        workspace: &mut Workspace,
        index: usize,
        window: &mut Window,
        cx: &mut Context<Workspace>,
    ) {
        workspace.rail.menu = None;
        cx.notify();
        let Some(id) = workspace
            .roster
            .projects
            .get(index)
            .and_then(|project| project.id)
        else {
            return;
        };
        let chosen = cx.prompt_for_paths(PathPromptOptions {
            files: true,
            directories: false,
            multiple: false,
            prompt: Some("Choose".into()),
        });
        cx.spawn_in(window, async move |this, cx| {
            let from = match chosen.await {
                Ok(Ok(Some(mut paths))) if !paths.is_empty() => paths.swap_remove(0),
                Ok(Err(error)) => {
                    tracing::error!("no picture chosen: {error:#}");
                    return;
                }
                _ => return,
            };
            let set = cx
                .background_spawn(async move { coxd::project::project_icon::set(id, &from) })
                .await;
            if let Err(error) = set {
                tracing::error!("the project's icon was not set: {error:#}");
            }
            this.update(cx, |workspace, cx| Self::read_icon(workspace, id, cx))
                .ok();
        })
        .detach();
    }

    /// Has the agent a new chat talks to read the project at `index` and
    /// draw it an icon, in the background, its square marked meanwhile
    /// (see [`coxd::project::project_icon::generate`]).
    pub(super) fn generate_icon(
        workspace: &mut Workspace,
        index: usize,
        cx: &mut Context<Workspace>,
    ) {
        workspace.rail.menu = None;
        cx.notify();
        let Some(project) = workspace.roster.projects.get(index) else {
            return;
        };
        let (Some(id), Some(agents)) = (project.id, workspace.agents.clone()) else {
            return;
        };
        if !workspace.rail.drawing.insert(id) {
            return;
        }
        workspace.rail.not_drawn.remove(&id);
        let name = project.name.to_string();
        let folder = project.folder.clone();
        Overlays::follow_project_card(workspace, cx);
        // The agent takes as long as it reads the project, which is no
        // work for the executor's own threads.
        let (drawn, heard) = tokio::sync::oneshot::channel();
        std::thread::Builder::new()
            .name("project-icon".to_owned())
            .spawn(move || {
                let _ = drawn.send(coxd::project::project_icon::generate(
                    &agents, id, &name, &folder,
                ));
            })
            .expect("a thread starts");
        cx.spawn(async move |this, cx| {
            let drawn = heard
                .await
                .unwrap_or_else(|_| Err(anyhow::anyhow!("the drawing stopped")));
            this.update(cx, |workspace, cx| {
                workspace.rail.drawing.remove(&id);
                if let Err(error) = drawn {
                    tracing::error!("no icon was drawn for the project: {error:#}");
                    workspace.rail.not_drawn.insert(id, format!("{error:#}"));
                }
                Self::read_icon(workspace, id, cx);
            })
            .ok();
        })
        .detach();
    }

    /// Takes away the icon of the project at `index`, which the rail then
    /// draws as a folder.
    pub(super) fn remove_icon(
        workspace: &mut Workspace,
        index: usize,
        cx: &mut Context<Workspace>,
    ) {
        workspace.rail.menu = None;
        let Some(id) = workspace
            .roster
            .projects
            .get(index)
            .and_then(|project| project.id)
        else {
            return;
        };
        if let Err(error) = coxd::project::project_icon::remove(id) {
            tracing::error!("the project's icon was not removed: {error:#}");
        }
        Self::read_icon(workspace, id, cx);
    }

    /// Reads again the icon of the project kept as `id`, as it is now.
    pub(super) fn read_icon(workspace: &mut Workspace, id: ProjectId, cx: &mut Context<Workspace>) {
        if let Some(project) = workspace
            .roster
            .projects
            .iter_mut()
            .find(|p| p.id == Some(id))
        {
            project.icon = icon_of(id);
        }
        Overlays::follow_project_card(workspace, cx);
        cx.notify();
    }
}

/// What the square of `project` on the rail shows: Cox's icon for Cox's
/// own, the home's, or else the icon the human gave the project, filling
/// the square inside its edge, or else a folder, standing up as a
/// control does; the edge marks it chosen, and, dashed in the accent, that an agent draws it an icon.
fn project_square(square: Div, project: &Project, home: bool, chosen: bool, drawing: bool) -> Div {
    // The edges are seen through, `0xRRGGBBAA`.
    let (ground, edge, ink) = if chosen {
        (ACCENT_GROUND, ACCENT << 8 | 0xff, ACCENT)
    } else {
        (PANE, CONTROL.edge, FAINT)
    };
    if home {
        return square.child(app_icon(PROJECT_SIZE));
    }
    let square = square
        .rounded(px(PROJECT_RADIUS))
        .border_1()
        .border_color(rgba(edge))
        .shadow(depth::shadows(CONTROL))
        .when(drawing, |square| {
            square.border_dashed().border_color(rgb(ACCENT))
        })
        .when(project.missing, |square| {
            square
                .border_dashed()
                .border_color(rgb(ASKING))
                .opacity(0.7)
        });
    match project.icon.clone() {
        Some(picture) => square.child(
            img(picture)
                .size(px(PROJECT_SIZE - 2.))
                .rounded(px(PROJECT_RADIUS - 1.)),
        ),
        None => square
            .bg(rgb(ground))
            .when(!chosen, |square| square.hover(|style| style.bg(rgb(HOVER))))
            .child(icon(Icon::Folder, 18., ink)),
    }
}

/// The mark over the bottom right of the square of the project at
/// `index`, on the rail, whose folder is not there.
fn missing_badge(index: usize) -> Div {
    badge(ASKING, px(11.), "?")
        .debug_selector(move || format!("project-{}-missing", index + 1))
        .bottom(px(-5.))
        .right(px(-5.))
}

/// The count over the top right of the project's square, on the rail, at
/// `index`: how many of its chats need the human, in amber when one of
/// them `asks`.
fn waiting_badge(index: usize, waiting: usize, asks: bool) -> Div {
    badge(
        if asks { ASKING } else { ACCENT },
        px(10.),
        waiting.to_string(),
    )
    .debug_selector(move || format!("project-{}-waiting", index + 1))
    .top(px(-5.))
    .right(px(-5.))
}

/// A badge over a corner of a project's square, placed by the caller: a
/// disc in `color`, or a pill when `label` is wider than a digit, ringed
/// in the ground so that it stands off the square.
///
/// The ring is a disc of the ground under the colored one, not a border:
/// gpui smooths the edges of a border and of the background under it
/// apart, and the background's color would show as a thin halo outside
/// the ring.
fn badge(color: u32, size: Pixels, label: impl Into<SharedString>) -> Div {
    div()
        .absolute()
        .p(px(2.))
        .rounded_full()
        .bg(rgb(GROUND))
        .child(
            div()
                .min_w(px(13.))
                .h(px(13.))
                .px(px(3.))
                .flex()
                .items_center()
                .justify_center()
                .rounded_full()
                .bg(rgb(color))
                .text_color(rgb(GROUND))
                .text_size(size)
                .font_weight(FontWeight::BOLD)
                .child(label.into()),
        )
}
