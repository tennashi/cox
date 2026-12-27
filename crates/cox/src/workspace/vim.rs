//! What the window does for Vim's keys (see [`crate::vim`]): the
//! keyboard moved among the rail, the stage and the chat, a selection
//! moved along the rail or the list of chats, and the stage's tabs.

use cox_editor::fuzzy;
use gpui::{App, AppContext as _, Context, Entity, Focusable as _, Window};

use super::list_rows::ListRow;
use super::overlays::Overlays;
use super::{Workspace, restarting};
use crate::stage::Tabs;
use crate::vim::ex::{Does, Names};
use crate::vim::keymap::{Act, Toward, Width};
use crate::vim::line::{Line, OpenLine, Run};
use crate::vim::picker::Picker;
use crate::vim::{DoInWindow, Region};
use crate::workspace::widths::{self, Boundary};
use coxd::daemon::wire::ToDaemon;

/// The parts of the window `ctrl-w` moves the keyboard among, from left
/// to right as the window draws them, as Vim's windows, all at one level.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Part {
    Rail,
    /// The stage's column of tabs.
    Tabs,
    /// The tree of the project's files, beside the tab of a file.
    Tree,
    Stage,
    /// The chat's input.
    Chat,
    /// The chat's conversation, over its input.
    Reading,
    /// The list of chats, over the chat.
    List,
}

impl Part {
    fn of(region: Region) -> Self {
        match region {
            Region::Rail => Self::Rail,
            Region::Tabs => Self::Tabs,
            Region::List => Self::List,
            Region::Tree => Self::Tree,
            Region::Reading => Self::Reading,
            Region::Workspace | Region::Chat => Self::Chat,
            _ => Self::Stage,
        }
    }

    /// The part `toward` goes to from this one, of `parts`, left to
    /// right, if it goes to one: up from the chat's input to its
    /// conversation and on to the list of chats, and down back.
    fn toward(self, toward: Toward, parts: &[Self]) -> Option<Self> {
        let column = if matches!(self, Self::List | Self::Reading) {
            Self::Chat
        } else {
            self
        };
        let at = parts.iter().position(|part| *part == column)?;
        match toward {
            Toward::Left => at.checked_sub(1).map(|at| parts[at]),
            Toward::Right => parts.get(at + 1).copied(),
            Toward::Round => Some(parts[(at + 1) % parts.len()]),
            Toward::Up => match self {
                Self::Chat => Some(Self::Reading),
                Self::Reading => Some(Self::List),
                _ => None,
            },
            Toward::Down => matches!(self, Self::List | Self::Reading).then_some(Self::Chat),
        }
    }
}

/// What a key that changes widths does.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Widens {
    /// Moves a boundary so that its part gets this many steps wider, or
    /// narrower when negative.
    Step(Boundary, f32),
    /// Puts every boundary back where it starts.
    Reset,
}

impl Part {
    /// What `width` does with the keyboard in this part, if anything:
    /// the column of tabs and the chat's panel get wider themselves, the
    /// stage as the chat's panel gets narrower, and nothing of the rail
    /// moves.
    fn widens(self, width: Width) -> Option<Widens> {
        let own = match self {
            Self::Rail => None,
            Self::Tabs => Some((Boundary::Column, 1.)),
            Self::Tree | Self::Stage => Some((Boundary::Chat, -1.)),
            Self::Chat | Self::Reading | Self::List => Some((Boundary::Chat, 1.)),
        };
        match width {
            Width::Wider => own.map(|(boundary, wider)| Widens::Step(boundary, wider)),
            Width::Narrower => own.map(|(boundary, wider)| Widens::Step(boundary, -wider)),
            Width::Even => Some(Widens::Reset),
        }
    }
}

/// Vim's keys in the window, and the line at its foot that `:` and `/`
/// open: what they do reaches every part of the window, so each takes
/// it whole.
pub(super) struct Vim {
    line: Entity<Line>,
}

impl Vim {
    /// Vim's keys in a window whose line is closed.
    pub(super) fn new(window: &mut Window, cx: &mut Context<Workspace>) -> Self {
        Self {
            line: cx.new(|cx| Line::new(window, cx)),
        }
    }

    /// The line at the window's foot.
    pub(super) fn line(&self) -> &Entity<Line> {
        &self.line
    }

    /// Says `said` on the line at the window's foot.
    fn say(&self, said: impl Into<String>, cx: &mut App) {
        self.line.update(cx, |line, cx| line.say(said, cx));
    }

    pub(super) fn act(
        workspace: &mut Workspace,
        &DoInWindow { act, region, count }: &DoInWindow,
        window: &mut Window,
        cx: &mut Context<Workspace>,
    ) {
        let times = count.map_or(1, |count| usize::try_from(count).unwrap_or(usize::MAX));
        match act {
            Act::Go(toward) => {
                let parts: &[Part] = match workspace.staging.centered(&workspace.roster) {
                    Some(stage) if (stage.shows_files)(cx) => {
                        &[Part::Rail, Part::Tabs, Part::Tree, Part::Stage, Part::Chat]
                    }
                    Some(_) => &[Part::Rail, Part::Tabs, Part::Stage, Part::Chat],
                    None => &[Part::Rail, Part::Chat],
                };
                if let Some(part) = Part::of(region).toward(toward, parts) {
                    Self::go(workspace, part, window, cx);
                }
            }
            Act::Pick(pick) if region == Region::Tabs => {
                Self::tabs(workspace, Tabs::Pick(pick, times), window, cx);
            }
            Act::Pick(pick) => {
                let rows = match region {
                    Region::Rail => workspace.roster.rail_rows().len(),
                    Region::List => workspace.list_rows().rows.len(),
                    _ => return,
                };
                if let Some(picker) = Self::picker(workspace, region) {
                    picker.pick(pick, times, rows);
                    cx.notify();
                }
            }
            Act::Open if region == Region::Tabs => {
                Self::tabs(workspace, Tabs::ShowPicked, window, cx);
            }
            Act::Open => Self::open_picked(workspace, region, window, cx),
            Act::New => {
                let project = match region {
                    Region::Rail => workspace.rail.picked(&workspace.roster),
                    _ => None,
                }
                .unwrap_or(workspace.roster.chosen);
                let folder = workspace.roster.projects[project].folder.clone();
                workspace.open(Some(folder), window, cx);
            }
            Act::NextTab => Self::tabs(
                workspace,
                if count.is_some() {
                    Tabs::Number(times)
                } else {
                    Tabs::Along(1)
                },
                window,
                cx,
            ),
            Act::PreviousTab => Self::tabs(
                workspace,
                Tabs::Along(-isize::try_from(times).unwrap_or(1)),
                window,
                cx,
            ),
            Act::CloseTab => Self::tabs(workspace, Tabs::Close, window, cx),
            Act::Menu => Self::tabs(workspace, Tabs::Menu, window, cx),
            Act::Width(width) => {
                #[expect(
                    clippy::cast_precision_loss,
                    reason = "a count of steps, far below what f32 keeps exactly"
                )]
                let steps = times.min(1000) as f32;
                match Part::of(region).widens(width) {
                    Some(Widens::Step(boundary, wider)) => {
                        widths::step(boundary, steps * wider, cx);
                    }
                    Some(Widens::Reset) => widths::reset(None, cx),
                    None => {}
                }
            }
        }
    }

    /// Opens the line at the window's foot, with the names of the chats
    /// of the project chosen and of the projects for a command to go on
    /// to.
    pub(super) fn open_line(
        workspace: &mut Workspace,
        open: &OpenLine,
        window: &mut Window,
        cx: &mut Context<Workspace>,
    ) {
        let line = workspace.vim.line.clone();
        let names = Names {
            chats: workspace
                .panel
                .findable(&workspace.roster)
                .into_iter()
                .map(|index| workspace.roster.chats[index].name().to_owned())
                .collect(),
            projects: workspace
                .roster
                .rail_rows()
                .into_iter()
                .map(|index| workspace.roster.projects[index].name().to_owned())
                .collect(),
            actions: cx
                .all_action_names()
                .iter()
                .map(|name| (*name).to_owned())
                .collect(),
        };
        line.update(cx, |line, cx| line.open(open.prompt, names, window, cx));
    }

    /// Carries out a command of the line at the window's foot.
    pub(super) fn run(
        workspace: &mut Workspace,
        run: &Run,
        window: &mut Window,
        cx: &mut Context<Workspace>,
    ) {
        let shown = workspace.roster.chats.shown_index();
        let args = run.args.as_str();
        match run.does {
            Does::Quit => Self::tabs(workspace, Tabs::Close, window, cx),
            Does::Reload => Self::tabs(workspace, Tabs::Reload, window, cx),
            Does::Back => Self::tabs(workspace, Tabs::Back, window, cx),
            Does::Forward => Self::tabs(workspace, Tabs::Forward, window, cx),
            Does::Open(follow) => Self::tabs(
                workspace,
                Tabs::Open {
                    line: args.to_owned(),
                    follow,
                },
                window,
                cx,
            ),
            Does::Stop => {
                if let Some(chat) = workspace.roster.shown() {
                    workspace.tell(ToDaemon::Stop { key: chat.key });
                }
            }
            Does::New => {
                let folder = workspace
                    .roster
                    .projects
                    .get(workspace.roster.chosen)
                    .map(|project| project.folder.clone());
                workspace.open(folder, window, cx);
            }
            Does::Settings => Overlays::open_settings(workspace, window, cx),
            Does::Resolve => match shown {
                Some(index) => {
                    let resolved = workspace.roster.chats[index].is_resolved();
                    workspace.resolve(index, !resolved, cx);
                }
                None => workspace.vim.say("No chat is shown", cx),
            },
            Does::Chat => match Self::fitting(
                &workspace.panel.findable(&workspace.roster),
                args,
                |index| workspace.roster.chats[index].name(),
            ) {
                Some(index) => workspace.show(index, window, cx),
                None => workspace.vim.say(format!("No chat fits {args}"), cx),
            },
            Does::Project => {
                match Self::fitting(&workspace.roster.rail_rows(), args, |index| {
                    workspace.roster.projects[index].name()
                }) {
                    Some(index) => workspace.choose(index, window, cx),
                    None => workspace.vim.say(format!("No project fits {args}"), cx),
                }
            }
            Does::Restart => restarting::restart(&workspace.vim.line, cx),
            Does::Help => {}
        }
    }

    /// Asks `tabs` of the stage in the middle of the window.
    fn tabs(workspace: &Workspace, tabs: Tabs, window: &mut Window, cx: &mut App) {
        workspace
            .staging
            .by_keys(&workspace.roster, tabs, window, cx);
    }

    /// The one of `rows` whose name, as `name` tells it, `args` fits
    /// best.
    fn fitting<'a>(rows: &[usize], args: &str, name: impl Fn(usize) -> &'a str) -> Option<usize> {
        let names: Vec<String> = rows.iter().map(|index| name(*index).to_owned()).collect();
        let best = fuzzy::find(args, &names, 1).into_iter().next()?;
        let place = names.iter().position(|name| name == best)?;
        rows.get(place).copied()
    }

    fn picker(workspace: &mut Workspace, region: Region) -> Option<&mut Picker> {
        match region {
            Region::Rail => Some(&mut workspace.rail.picker),
            Region::List => Some(&mut workspace.panel.picker),
            _ => None,
        }
    }

    /// Opens what is selected: the project on the rail, which shows its
    /// chat, the chat in the list, with the keyboard in its input, or
    /// the chats "n done" stands for, which it closes if they are open.
    fn open_picked(
        workspace: &mut Workspace,
        region: Region,
        window: &mut Window,
        cx: &mut Context<Workspace>,
    ) {
        match region {
            Region::Rail => {
                if let Some(index) = workspace.rail.picked(&workspace.roster) {
                    workspace.choose(index, window, cx);
                }
            }
            Region::List => {
                let rows = workspace.list_rows().rows;
                let Some(last) = rows.len().checked_sub(1) else {
                    return;
                };
                match rows[workspace.panel.picker.at.min(last)] {
                    ListRow::Chat { index, .. } => workspace.show(index, window, cx),
                    ListRow::Done { under, .. } => {
                        if let Some(id) = workspace.roster.chats[under].kept() {
                            workspace.panel.toggle_done(id);
                        }
                        cx.notify();
                    }
                }
            }
            _ => {}
        }
    }

    /// Moves the keyboard to `part`, its selection on what is chosen or
    /// shown there.
    fn go(workspace: &mut Workspace, part: Part, window: &mut Window, cx: &mut Context<Workspace>) {
        match part {
            Part::Rail => {
                let rows = workspace.roster.rail_rows();
                workspace.rail.picker.at = rows
                    .iter()
                    .position(|index| *index == workspace.roster.chosen)
                    .unwrap_or(0);
                workspace.panel.close_list();
                window.focus(&workspace.rail.picker.focus);
            }
            Part::Tabs => {
                workspace.panel.close_list();
                Self::tabs(workspace, Tabs::FocusColumn, window, cx);
            }
            Part::Tree => {
                workspace.panel.close_list();
                Self::tabs(workspace, Tabs::FocusFiles, window, cx);
            }
            Part::Stage => {
                workspace.panel.close_list();
                Self::tabs(workspace, Tabs::Focus, window, cx);
            }
            Part::Chat => {
                workspace.panel.show_chat();
                window.focus(&workspace.focus_handle(cx));
            }
            Part::Reading => {
                let Some(view) = workspace
                    .roster
                    .shown()
                    .and_then(super::Chat::view)
                    .cloned()
                else {
                    return Self::go(workspace, Part::List, window, cx);
                };
                workspace.panel.show_chat();
                view.update(cx, |view, cx| view.read_by_keys(window, cx));
            }
            Part::List => {
                let shown = workspace.roster.chats.shown_index();
                workspace.panel.picker.at = workspace
                    .list_rows()
                    .rows
                    .iter()
                    .position(
                        |row| matches!(row, ListRow::Chat { index, .. } if Some(*index) == shown),
                    )
                    .unwrap_or(0);
                workspace.panel.open_list();
                window.focus(&workspace.panel.picker.focus);
            }
        }
        cx.notify();
    }
}

#[cfg(test)]
mod tests {
    use super::{Part, Widens};
    use crate::vim::Region;
    use crate::vim::keymap::Toward;

    const ALL: &[Part] = &[Part::Rail, Part::Stage, Part::Chat];

    #[test]
    fn control_w_goes_left_and_right_as_the_window_draws_its_parts() {
        let from = |region| Part::of(region);
        assert_eq!(
            from(Region::Chat).toward(Toward::Left, ALL),
            Some(Part::Stage)
        );
        assert_eq!(
            from(Region::Code).toward(Toward::Left, ALL),
            Some(Part::Rail)
        );
        assert_eq!(from(Region::Rail).toward(Toward::Left, ALL), None);
        assert_eq!(
            from(Region::List).toward(Toward::Left, ALL),
            Some(Part::Stage)
        );
        assert_eq!(from(Region::Chat).toward(Toward::Right, ALL), None);
        assert_eq!(
            from(Region::Chat).toward(Toward::Round, ALL),
            Some(Part::Rail)
        );
        assert_eq!(
            from(Region::Workspace).toward(Toward::Up, ALL),
            Some(Part::Reading)
        );
        assert_eq!(
            from(Region::Reading).toward(Toward::Up, ALL),
            Some(Part::List)
        );
        assert_eq!(
            from(Region::List).toward(Toward::Down, ALL),
            Some(Part::Chat)
        );
        assert_eq!(
            from(Region::Reading).toward(Toward::Down, ALL),
            Some(Part::Chat)
        );
        assert_eq!(
            from(Region::Reading).toward(Toward::Left, ALL),
            Some(Part::Stage),
            "the conversation is the chat's, left and right"
        );
        assert_eq!(
            from(Region::Reading).toward(Toward::Round, ALL),
            Some(Part::Rail)
        );
        assert_eq!(from(Region::Rail).toward(Toward::Up, ALL), None);
        let files = &[Part::Rail, Part::Tree, Part::Stage, Part::Chat];
        assert_eq!(
            from(Region::Rail).toward(Toward::Right, files),
            Some(Part::Tree)
        );
        assert_eq!(
            from(Region::Tree).toward(Toward::Right, files),
            Some(Part::Stage)
        );
        assert_eq!(
            from(Region::Code).toward(Toward::Left, files),
            Some(Part::Tree)
        );
        assert_eq!(
            from(Region::Tree).toward(Toward::Left, files),
            Some(Part::Rail)
        );
        let no_stage = &[Part::Rail, Part::Chat];
        assert_eq!(
            from(Region::Rail).toward(Toward::Right, no_stage),
            Some(Part::Chat)
        );
    }

    #[test]
    fn control_w_goes_through_the_column_of_tabs_between_the_rail_and_the_stage() {
        let from = |region| Part::of(region);
        let parts = &[Part::Rail, Part::Tabs, Part::Stage, Part::Chat];
        assert_eq!(
            from(Region::Page).toward(Toward::Left, parts),
            Some(Part::Tabs)
        );
        assert_eq!(
            from(Region::Tabs).toward(Toward::Left, parts),
            Some(Part::Rail)
        );
        assert_eq!(
            from(Region::Rail).toward(Toward::Right, parts),
            Some(Part::Tabs)
        );
        assert_eq!(
            from(Region::Tabs).toward(Toward::Right, parts),
            Some(Part::Stage)
        );
        assert_eq!(
            from(Region::Rail).toward(Toward::Round, parts),
            Some(Part::Tabs)
        );
        assert_eq!(from(Region::Tabs).toward(Toward::Up, parts), None);
        let files = &[Part::Rail, Part::Tabs, Part::Tree, Part::Stage, Part::Chat];
        assert_eq!(
            from(Region::Tree).toward(Toward::Left, files),
            Some(Part::Tabs)
        );
        assert_eq!(
            from(Region::Tabs).toward(Toward::Right, files),
            Some(Part::Tree)
        );
    }

    #[test]
    fn control_w_widens_the_part_with_the_keyboard() {
        use crate::vim::keymap::Width;
        use crate::workspace::widths::Boundary;

        let of = |region, width| Part::of(region).widens(width);
        for region in [
            Region::Chat,
            Region::Workspace,
            Region::Reading,
            Region::List,
        ] {
            assert_eq!(
                of(region, Width::Wider),
                Some(Widens::Step(Boundary::Chat, 1.)),
                "{region:?}"
            );
            assert_eq!(
                of(region, Width::Narrower),
                Some(Widens::Step(Boundary::Chat, -1.))
            );
        }
        for region in [Region::Page, Region::Code, Region::Tree] {
            assert_eq!(
                of(region, Width::Wider),
                Some(Widens::Step(Boundary::Chat, -1.)),
                "the stage is wider as the chat is narrower: {region:?}"
            );
            assert_eq!(
                of(region, Width::Narrower),
                Some(Widens::Step(Boundary::Chat, 1.))
            );
        }
        assert_eq!(of(Region::Rail, Width::Wider), None);
        assert_eq!(of(Region::Rail, Width::Narrower), None);
        assert_eq!(
            of(Region::Tabs, Width::Wider),
            Some(Widens::Step(Boundary::Column, 1.)),
            "in the column of tabs, the column"
        );
        assert_eq!(
            of(Region::Tabs, Width::Narrower),
            Some(Widens::Step(Boundary::Column, -1.))
        );
        for region in [Region::Rail, Region::Tabs, Region::Chat, Region::Page] {
            assert_eq!(of(region, Width::Even), Some(Widens::Reset));
        }
    }
}
