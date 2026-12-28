//! What opens over the whole window: the settings screen, and the card
//! of a project, where the human edits one or makes one.

pub(crate) mod project_card;
pub(super) mod sheet;

use gpui::{
    AnyView, App, Context, Entity, FocusHandle, Focusable as _, MouseButton, Subscription, Window,
    deferred, div, prelude::*, px,
};

use self::project_card::{
    KeepAel, Make, NewProjectCard, ProjectCard, Rename, SetAbout, Standing, ToIcon,
};
use super::rail::Rail;
use super::{BACKDROP, Workspace};
use crate::settings::view::{
    Asked, Dismissed, HomeChanged, PhoneChanged, SettingsView, UnpairPhones,
};
use crate::vim::hints::{self, Part};
use cox_core::store::{ChatId, ProjectId};
use coxd::daemon::Link;
use coxd::daemon::wire::{Over, ToDaemon};
use coxd::reading::theme::GAP;

/// The card of a project open over the window: one at a time.
enum OpenCard {
    /// The card where the human edits a project, and what hears it.
    Edit {
        card: Entity<ProjectCard>,
        _heard: [Subscription; 5],
    },
    /// The card where the human makes a project, and what hears it: the
    /// project is not there until they ask for it there.
    Make {
        card: Entity<NewProjectCard>,
        _heard: [Subscription; 2],
    },
}

/// The settings screen and the card of a project, over the window: one
/// of each at a time, the settings over the card.
pub(super) struct Overlays {
    /// Where what the human sets in them goes.
    link: Link,
    /// Whether `--home` gave the home, where Cox's own chats work, for this
    /// run, ahead of what the settings keep.
    home_given: bool,
    /// The settings screen, while it is open.
    settings: Option<(Entity<SettingsView>, [Subscription; 5])>,
    /// The card where the human edits a project, or makes one, while it
    /// is open.
    card: Option<OpenCard>,
    /// What the daemon was last told is open over the window.
    told: Option<Over>,
}

impl Overlays {
    /// Nothing open over the window, which tells the daemon through
    /// `link`; `home_given` says whether `--home` gave the home for this
    /// run.
    pub(super) fn new(link: Link, home_given: bool) -> Self {
        Self {
            link,
            home_given,
            settings: None,
            card: None,
            told: None,
        }
    }

    /// What is open over the window now: the settings, which cover a
    /// card, or the card.
    fn over(&self, cx: &App) -> Option<Over> {
        if self.settings.is_some() {
            return Some(Over::Settings);
        }
        match self.card.as_ref()? {
            OpenCard::Edit { card, .. } => Some(Over::Project {
                project: card.read(cx).project(),
            }),
            OpenCard::Make { .. } => Some(Over::NewProject),
        }
    }

    /// Tells the daemon what is open over the window, when it is not
    /// what it was last told: asked as the window is drawn, so that every
    /// way one of them opens or closes is told.
    pub(super) fn tell_over(&mut self, cx: &App) {
        let over = self.over(cx);
        if over != self.told {
            self.told = over;
            self.link.send(ToDaemon::Over { over });
        }
    }

    /// Where the keyboard goes while one of them is open: the settings'
    /// input, or the card's.
    pub(super) fn focus(&self, cx: &App) -> Option<FocusHandle> {
        if let Some((settings, _)) = &self.settings {
            return Some(settings.focus_handle(cx));
        }
        match self.card.as_ref()? {
            OpenCard::Edit { card, .. } => Some(card.focus_handle(cx)),
            OpenCard::Make { card, .. } => Some(card.focus_handle(cx)),
        }
    }

    /// The settings screen, while it is open.
    #[must_use]
    pub(super) fn settings(&self) -> Option<&Entity<SettingsView>> {
        self.settings.as_ref().map(|(view, _)| view)
    }

    /// The card where the human edits a project, while it is open.
    #[must_use]
    pub(super) fn project_card(&self) -> Option<&Entity<ProjectCard>> {
        match &self.card {
            Some(OpenCard::Edit { card, .. }) => Some(card),
            _ => None,
        }
    }

    /// The card where the human makes a project, while it is open.
    #[must_use]
    pub(super) fn new_project_card(&self) -> Option<&Entity<NewProjectCard>> {
        match &self.card {
            Some(OpenCard::Make { card, .. }) => Some(card),
            _ => None,
        }
    }

    /// Opens the settings screen over the window, with the keyboard in it.
    pub(super) fn open_settings(
        workspace: &mut Workspace,
        window: &mut Window,
        cx: &mut Context<Workspace>,
    ) {
        workspace.panel.close_menu();
        workspace.panel.close_list();
        let view = if let Some((view, _)) = &workspace.overlays.settings {
            view.clone()
        } else {
            let home = workspace.roster.home().to_owned();
            let given = workspace.overlays.home_given;
            let view = cx.new(|cx| SettingsView::new(home, given, window, cx));
            let changed = cx.subscribe(&view, |workspace, _, HomeChanged(home), cx| {
                workspace.overlays.home_given = false;
                workspace.overlays.link.send(ToDaemon::Home {
                    home: home.clone(),
                    set: true,
                });
                cx.notify();
            });
            let dismissed =
                cx.subscribe_in(&view, window, |workspace, _, Dismissed, window, cx| {
                    Self::close_settings(workspace, window, cx);
                });
            let unpair = cx.subscribe(&view, |workspace, _, UnpairPhones, _| {
                workspace.overlays.link.send(ToDaemon::UnpairPhones);
            });
            let asked = cx.subscribe(&view, |workspace, _, Asked(ask), _| {
                workspace.overlays.link.send(ToDaemon::Mcp(ask.clone()));
            });
            let phone = cx.subscribe(&view, |workspace, _, PhoneChanged, _| {
                workspace.overlays.link.send(ToDaemon::PhoneChanged);
            });
            workspace.overlays.settings =
                Some((view.clone(), [changed, dismissed, unpair, phone, asked]));
            // The screen shows how the MCP servers stand from the first.
            workspace
                .overlays
                .link
                .send(ToDaemon::Mcp(coxd::programs::mcp::Ask::Look));
            view
        };
        window.focus(&view.focus_handle(cx));
        cx.notify();
    }

    /// Closes the settings screen, giving the keyboard back to the chat
    /// shown.
    pub(super) fn close_settings(
        workspace: &mut Workspace,
        window: &mut Window,
        cx: &mut Context<Workspace>,
    ) {
        if let Some((view, subscriptions)) = workspace.overlays.settings.take() {
            view.update(cx, SettingsView::save_all);
            // The screen, and what hears it, stay until what keeping told,
            // as a home set, has reached the window.
            cx.defer(move |_| drop((view, subscriptions)));
            window.focus(&workspace.focus_handle(cx));
            cx.notify();
        }
    }

    /// Opens the card where the human makes a project over the window,
    /// with the keyboard in its input: the project, in a folder of its
    /// own in the projects of Cox's home, with a chat in it, is made
    /// once they ask for it there, and not before. The settings, while
    /// they are open, cover it, so it stays closed under them.
    pub(super) fn new_project(
        workspace: &mut Workspace,
        window: &mut Window,
        cx: &mut Context<Workspace>,
    ) {
        if workspace.overlays.settings.is_some() {
            return;
        }
        Self::close_project_card(workspace, window, cx);
        workspace.rail.close_menu();
        workspace.panel.close_menu();
        workspace.panel.close_list();
        if let Some(card) = workspace.overlays.new_project_card() {
            return window.focus(&card.focus_handle(cx));
        }
        let projects = workspace.roster.home().join(coxd::settings::PROJECTS);
        let listed = workspace
            .roster
            .projects
            .iter()
            .filter(|project| !project.deleted)
            .map(|project| project.folder.clone())
            .collect();
        let card = cx.new(|cx| NewProjectCard::new(projects, listed, window, cx));
        let made = cx.subscribe_in(&card, window, |workspace, _, Make(draft), window, cx| {
            workspace
                .overlays
                .link
                .send(ToDaemon::NewProject(draft.clone()));
            Self::close_new_project_card(workspace, window, cx);
        });
        let dismissed = cx.subscribe_in(
            &card,
            window,
            |workspace, _, project_card::Dismissed, window, cx| {
                Self::close_new_project_card(workspace, window, cx);
            },
        );
        window.focus(&card.focus_handle(cx));
        workspace.overlays.card = Some(OpenCard::Make {
            card,
            _heard: [made, dismissed],
        });
        cx.notify();
    }

    /// Closes the card where the human makes a project, forgetting what
    /// they typed there, and gives the keyboard back to the chat shown.
    pub(super) fn close_new_project_card(
        workspace: &mut Workspace,
        window: &mut Window,
        cx: &mut Context<Workspace>,
    ) {
        if workspace.overlays.new_project_card().is_some() {
            workspace.overlays.card = None;
            window.focus(&workspace.focus_handle(cx));
            cx.notify();
        }
    }

    /// Opens the card of the project kept as `project`, made with a first
    /// directory given, and has it make, or clone, what `typed` names.
    pub(super) fn make_first_directory(
        workspace: &mut Workspace,
        project: ProjectId,
        typed: &str,
        window: &mut Window,
        cx: &mut Context<Workspace>,
    ) {
        let Some(index) = workspace
            .roster
            .projects
            .iter()
            .position(|p| p.id == Some(project))
        else {
            return;
        };
        Self::open_project_card(workspace, index, window, cx);
        if let Some(card) = workspace.overlays.project_card() {
            card.clone()
                .update(cx, |card, cx| card.make_directory_of(typed, cx));
        }
    }

    /// How the project at `index` stands, for its card.
    fn standing(workspace: &Workspace, index: usize) -> Standing {
        let project = &workspace.roster.projects[index];
        Standing {
            folder: project.folder.clone(),
            missing: project.missing,
            icon: project.icon.clone(),
            about: project.about.clone(),
            ael: project.ael,
            drawing: workspace
                .rail
                .drawing(project.id, workspace.agents.is_some()),
            at_work: workspace.roster.project_at_work(index),
            busy: workspace
                .chats(index)
                .filter(|chat| !chat.is_resolved())
                .filter_map(|chat| chat.kept().map(ChatId::number))
                .collect(),
        }
    }

    /// Opens the card of the project at `index` over the window, with the
    /// keyboard in its input.
    pub(super) fn open_project_card(
        workspace: &mut Workspace,
        index: usize,
        window: &mut Window,
        cx: &mut Context<Workspace>,
    ) {
        workspace.rail.close_menu();
        workspace.panel.close_menu();
        workspace.panel.close_list();
        let Some(project) = workspace.roster.projects.get(index) else {
            return;
        };
        let Some(id) = project.id else {
            return;
        };
        let standing = Self::standing(workspace, index);
        let card = cx.new(|cx| ProjectCard::new(id, standing, window, cx));
        let renamed = cx.subscribe(&card, move |workspace, _, Rename(name), _| {
            workspace.overlays.link.send(ToDaemon::RenameProject {
                project: id,
                name: name.clone(),
            });
        });
        let told = cx.subscribe(&card, move |workspace, _, SetAbout(about), _| {
            workspace.overlays.link.send(ToDaemon::SetAbout {
                project: id,
                about: about.clone(),
            });
        });
        let kept = cx.subscribe(&card, move |workspace, _, &KeepAel(ael), _| {
            workspace
                .overlays
                .link
                .send(ToDaemon::KeepAel { project: id, ael });
        });
        let dismissed = cx.subscribe_in(
            &card,
            window,
            |workspace, _, project_card::Dismissed, window, cx| {
                Self::close_project_card(workspace, window, cx);
            },
        );
        let iconed = cx.subscribe_in(
            &card,
            window,
            move |workspace, _, to: &ToIcon, window, cx| {
                let Some(index) = workspace
                    .roster
                    .projects
                    .iter()
                    .position(|project| project.id == Some(id))
                else {
                    return;
                };
                match to {
                    ToIcon::Choose => Rail::choose_icon(workspace, index, window, cx),
                    ToIcon::Generate => Rail::generate_icon(workspace, index, cx),
                    ToIcon::Remove => Rail::remove_icon(workspace, index, cx),
                }
            },
        );
        window.focus(&card.focus_handle(cx));
        workspace.overlays.card = Some(OpenCard::Edit {
            card,
            _heard: [renamed, told, kept, dismissed, iconed],
        });
        cx.notify();
    }

    /// Closes the card of the project, renaming it as the human typed in
    /// it, and giving the keyboard back to the chat shown.
    pub(super) fn close_project_card(
        workspace: &mut Workspace,
        window: &mut Window,
        cx: &mut Context<Workspace>,
    ) {
        if let Some(card) = workspace.overlays.project_card().cloned() {
            workspace.overlays.card = None;
            let card = card.read(cx);
            let project = card.project();
            if let Some(SetAbout(about)) = card.told(cx) {
                workspace
                    .overlays
                    .link
                    .send(ToDaemon::SetAbout { project, about });
            }
            if let Some(Rename(name)) = card.renamed(cx) {
                workspace
                    .overlays
                    .link
                    .send(ToDaemon::RenameProject { project, name });
            }
            window.focus(&workspace.focus_handle(cx));
            cx.notify();
        }
    }

    /// Has the card of the project follow it as the daemon lists it now,
    /// or closes it once the project is gone.
    pub(super) fn follow_project_card(workspace: &mut Workspace, cx: &mut Context<Workspace>) {
        let Some(card) = workspace.overlays.project_card().cloned() else {
            return;
        };
        let id = card.read(cx).project();
        let Some(index) = workspace
            .roster
            .projects
            .iter()
            .position(|project| project.id == Some(id))
        else {
            workspace.overlays.card = None;
            return;
        };
        let standing = Self::standing(workspace, index);
        card.update(cx, |card, cx| card.follow(standing, cx));
    }

    /// The settings screen, over the window and dimming it, while it is
    /// open: a click beside it closes it.
    pub(super) fn render_settings(
        &self,
        cx: &mut Context<Workspace>,
    ) -> Option<impl IntoElement + use<>> {
        let (view, _) = self.settings.as_ref()?;
        Some(
            deferred(
                div()
                    .id("settings-backdrop")
                    .child(hints::cover())
                    .child(hints::part(Part::Settings))
                    .occlude()
                    .absolute()
                    .inset_0()
                    .flex()
                    .items_center()
                    .justify_center()
                    .p(px(GAP * 2.))
                    .bg(gpui::rgba(BACKDROP))
                    .on_mouse_down(
                        MouseButton::Left,
                        cx.listener(|workspace, _, window, cx| {
                            Self::close_settings(workspace, window, cx);
                        }),
                    )
                    .child(view.clone()),
            )
            .with_priority(3),
        )
    }

    /// The card of a project, or the one that makes a project, over the
    /// window and dimming it, while it is open: a click beside it closes
    /// it.
    pub(super) fn render_project_card(
        &self,
        cx: &mut Context<Workspace>,
    ) -> Option<impl IntoElement + use<>> {
        let card: AnyView = match self.card.as_ref()? {
            OpenCard::Edit { card, .. } => card.clone().into(),
            OpenCard::Make { card, .. } => card.clone().into(),
        };
        Some(
            deferred(
                div()
                    .id("project-card-backdrop")
                    .child(hints::cover())
                    .child(hints::part(Part::ProjectCard))
                    .occlude()
                    .absolute()
                    .inset_0()
                    .flex()
                    .items_center()
                    .justify_center()
                    .p(px(GAP * 2.))
                    .bg(gpui::rgba(BACKDROP))
                    .on_mouse_down(
                        MouseButton::Left,
                        cx.listener(|workspace, _, window, cx| {
                            Self::close_project_card(workspace, window, cx);
                            Self::close_new_project_card(workspace, window, cx);
                        }),
                    )
                    .child(card),
            )
            .with_priority(3),
        )
    }
}
