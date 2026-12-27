//! The bar along the top of the stage: the views of the project it keeps
//! in sight, what changed in its files, and the pages of the plugins, such
//! as the map, each by its icon but the one shown, as the column beside
//! the stage lists the rest of the tabs (see [`super::column`]); and, at
//! its end, the menu that opens another tab: a page, a terminal, a file,
//! chosen on the tree of the project's files, or an Android emulator of
//! each virtual device the SDK has. The button of what changed counts the
//! files that did, while the stage is open.

use crate::ui::depth::Stand as _;
use coxd::reading::theme::OVERLAY;
use std::path::{Path, PathBuf};
use std::time::Duration;

use gpui::{
    App, Context, Entity, Focusable, FontWeight, SharedString, Subscription, Task, Window, actions,
    deferred, div, prelude::*, px, rgb,
};

use super::Stage;
use super::files::code::Code;
use super::plugins::Plugin;
use super::tabs::groups;
use super::tabs::tab::{Tab, TabContent};
use super::tabs::typed::{Typed, typed};
use crate::ui::icons::{Icon, icon};
use crate::ui::input::{LineInput, Submitted};
use crate::ui::tip;
use crate::vim::hints::Hinted as _;
use crate::vim::keymap::Follow;
use coxd::programs::terminal::Program;
use coxd::reading::theme::{
    ACCENT, ASKING, DIM, FAINT, FOREGROUND, HOVER, RAISED, SELECTED, SURFACE,
};

/// How tall a view's button is, and the +, and how round each is.
const VIEW_HEIGHT: f32 = 28.;
const PLUS_SIZE: f32 = 32.;
const VIEW_RADIUS: f32 = 9.;
const PLUS_RADIUS: f32 = 10.;

/// The keys of the menu's items, as the menu shows them (see
/// [`crate::workspace::bind_keys`]).
#[cfg(target_os = "macos")]
const NEW_PAGE_KEY: &str = "⌘T";
#[cfg(not(target_os = "macos"))]
const NEW_PAGE_KEY: &str = "Ctrl+T";
#[cfg(target_os = "macos")]
const NEW_TERMINAL_KEY: &str = "⌃`";
#[cfg(not(target_os = "macos"))]
const NEW_TERMINAL_KEY: &str = "Ctrl+`";
#[cfg(target_os = "macos")]
const OPEN_FILE_KEY: &str = "⌘P";
#[cfg(not(target_os = "macos"))]
const OPEN_FILE_KEY: &str = "Ctrl+P";

/// How often the bar counts the files that changed, as the tab of what
/// changed looks again.
const COUNT_EVERY: Duration = Duration::from_secs(2);

actions!(
    stage,
    [
        /// Closes the menu of the stage's +.
        CloseMenu,
    ]
);

/// What the line at the top of the menu of the stage's + says while it
/// is empty.
const PLACEHOLDER: &str = "URL, file, search or !command";

/// The key context of the menu of the stage's +.
pub(crate) const MENU_CONTEXT: &str = "StageMenu";

/// The menu of the stage's +, while it is open: the line at its top,
/// where the human types a URL, a file, `!` and a command, or words to
/// search for with `engine`, whether the + or Vim's `t` opened it.
pub(super) struct Menu {
    input: Entity<LineInput>,
    engine: coxd::settings::SearchEngine,
    _typed: Subscription,
}

/// A view of the project that the bar keeps in sight, apart from the tabs.
#[derive(Debug, Clone, PartialEq, Eq)]
enum View {
    Changes,
    Plugin(String),
}

/// The plugin that shows what goes on in the folder.
const ACTIVITY: &str = "activity";

/// A page that draws files a project may not have, whose button shows
/// only for a project that has them, or with a tab of the page open.
struct Own {
    /// The plugin's name.
    name: &'static str,
    icon: Icon,
    /// Whether the project in a folder has a file of it: a look cheap
    /// enough to take every few seconds.
    any: fn(&Path) -> bool,
}

/// Those pages, in the order of their buttons: the Map, which shows the
/// contracts and the traces too.
const OWN: [Own; 1] = [Own {
    name: "map",
    icon: Icon::Map,
    any: |folder| !coxd::map::list(folder).is_empty() || coxd::contracts::contract::any(folder),
}];

/// The pages of [`OWN`] the project in `folder` has files of.
fn owned(folder: &Path) -> Vec<&'static str> {
    OWN.iter()
        .filter(|own| (own.any)(folder))
        .map(|own| own.name)
        .collect()
}

/// The pages of [`OWN`] whose buttons show: those the project has files
/// of, `owned`, and those with a tab open, among `views`.
fn shown_of(owned: &[&'static str], views: &[View]) -> Vec<&'static str> {
    OWN.iter()
        .map(|own| own.name)
        .filter(|name| owned.contains(name) || views.contains(&View::Plugin((*name).to_owned())))
        .collect()
}

/// What of each repository of a stage's folder the human chose to see on
/// its tab of what changed (see [`Stage::seen_on_changes`]).
#[derive(Default)]
struct Seen {
    checkouts: Vec<coxd::project::repositories::Chosen>,
    branches: Vec<coxd::project::repositories::ChosenBranch>,
    /// The branch each repository is compared with, by its name, if the
    /// human chose one.
    compared: Vec<(Option<String>, Option<String>)>,
}

/// Which of the views a project may not have it has: the pages of
/// [`OWN`], and a Git repository to show what changed in, its own or
/// among its directories, or a tab of each open already.
struct Present {
    pages: Vec<&'static str>,
    changes: bool,
}

impl Stage {
    /// What of each repository of the stage's folder the human chose to
    /// see on its tab of what changed, if it has one, which the bar counts
    /// the files changed in: the checkout, or the branch no checkout has,
    /// and the branch it is compared with.
    fn seen_on_changes(&self, cx: &App) -> Seen {
        self.tabs
            .iter()
            .find_map(|tab| match &tab.content {
                TabContent::Changes(changes) if changes.read(cx).folder() == self.cwd => {
                    let changes = changes.read(cx);
                    Some(Seen {
                        checkouts: changes.checkouts().to_vec(),
                        branches: changes.branches().to_vec(),
                        compared: changes.compared(),
                    })
                }
                _ => None,
            })
            .unwrap_or_default()
    }

    /// The view of the project `tab` shows, if it shows one: what changed
    /// in the project's files, or a plugin's page.
    fn view_of(&self, tab: &Tab, plugins: &[Plugin], cx: &App) -> Option<View> {
        match &tab.content {
            TabContent::Changes(changes) if changes.read(cx).folder() == self.cwd => {
                Some(View::Changes)
            }
            TabContent::Page { page, .. } => {
                let url = &page.read(cx).navigation().url;
                plugins
                    .iter()
                    .find(|plugin| url.starts_with(&format!("cox://{}/", plugin.name)))
                    .map(|plugin| View::Plugin(plugin.name.clone()))
            }
            _ => None,
        }
    }

    /// The rows of the column beside the stage: the tabs that are not
    /// views of the project, in their groups (see [`groups::rows`]).
    pub(super) fn column_rows(&self, cx: &App) -> Vec<groups::Row> {
        let plugins = self.plugins.list();
        let listed: Vec<(usize, Option<u64>)> = self
            .tabs
            .iter()
            .enumerate()
            .filter(|(_, tab)| self.view_of(tab, &plugins, cx).is_none())
            .map(|(index, tab)| (index, tab.owner))
            .collect();
        groups::rows(&listed)
    }

    /// The tabs that are not views of the project, by their indexes, in
    /// the order the column beside the stage lists them, which Vim's keys
    /// go along.
    pub(super) fn rest(&self, cx: &App) -> Vec<usize> {
        groups::listed(&self.column_rows(cx))
    }

    pub(super) fn render_bar(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let plugins = self.plugins.list();
        let shown = self
            .tabs
            .shown()
            .and_then(|tab| self.view_of(tab, &plugins, cx));
        let views: Vec<View> = self
            .tabs
            .iter()
            .filter_map(|tab| self.view_of(tab, &plugins, cx))
            .collect();
        div()
            .relative()
            .flex_shrink_0()
            .flex()
            .items_center()
            .gap_1()
            .pt(px(10.))
            .pb(px(8.))
            .pl(px(12.))
            .pr(px(10.))
            .child(Self::render_views(
                shown.as_ref(),
                plugins,
                &Present {
                    pages: shown_of(&self.owned, &views),
                    changes: self.changed.is_some() || views.contains(&View::Changes),
                },
                self.changed,
                self.waiting,
                cx,
            ))
            .child(div().flex_1())
            .child(
                div()
                    .id("stage-menu")
                    .debug_selector(|| "stage-menu".to_owned())
                    .flex_shrink_0()
                    .size(px(PLUS_SIZE))
                    .flex()
                    .items_center()
                    .justify_center()
                    .rounded(px(PLUS_RADIUS))
                    .text_color(rgb(FOREGROUND))
                    .cursor_pointer()
                    .when(self.menu.is_some(), |button| button.bg(rgb(SELECTED)))
                    .hover(|style| style.bg(rgb(HOVER)))
                    .child(icon(Icon::Plus, 15., FOREGROUND))
                    // The menu closes as the mouse goes down outside it,
                    // here too, so the button opens it as it comes up.
                    .on_hint_click(cx.listener(|stage, _, window, cx| {
                        stage.open_menu(window, cx);
                    })),
            )
            .children(
                self.menu
                    .as_ref()
                    .map(|menu| Self::render_menu(menu, self.folder_for_new(), cx)),
            )
            .children(self.render_tab_menu(cx))
    }

    /// The buttons of the views of the project, side by side in one
    /// ground, each by its icon, named where the mouse rests, but the one
    /// shown, which is marked and named: "Activity", counting the chats of
    /// the folder that wait for the human, "Map", "Traces" and "Contracts"
    /// when the project has one (see [`OWN`]),
    /// then "Changes" in a Git repository, or a project with one
    /// among its directories, then the other plugins, "Triggers" last.
    fn render_views(
        shown: Option<&View>,
        plugins: Vec<Plugin>,
        present: &Present,
        changed: Option<usize>,
        waiting: usize,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let button = |id: SharedString, view: View, label: SharedString, glyph: Icon| {
            view_button(shown == Some(&view), id, label, glyph)
        };
        let mut plugin = |plugin: Plugin| {
            let own = OWN.iter().find(|own| own.name == plugin.name);
            let glyph = own.map_or_else(
                || match plugin.name.as_str() {
                    ACTIVITY => Icon::Inbox,
                    "wiki" => Icon::Book,
                    "triggers" => Icon::Bolt,
                    _ => Icon::Plug,
                },
                |own| own.icon,
            );
            let name = plugin.name.clone();
            let counted = (plugin.name == ACTIVITY && waiting > 0).then(|| {
                div()
                    .debug_selector(|| "waiting-count".to_owned())
                    .text_size(px(11.5))
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_color(rgb(ASKING))
                    .child(waiting.to_string())
            });
            button(
                format!("plugin-{}", plugin.name).into(),
                View::Plugin(plugin.name),
                plugin.title.into(),
                glyph,
            )
            .children(counted)
            .on_hint_click(cx.listener(move |stage, _, window, cx| {
                stage.show_plugin(&name, "", window, cx);
            }))
        };
        let (ahead, rest): (Vec<Plugin>, Vec<Plugin>) = plugins.into_iter().partition(|plugin| {
            plugin.name == ACTIVITY || OWN.iter().any(|own| own.name == plugin.name)
        });
        let ahead: Vec<_> = ahead
            .into_iter()
            .filter(|plugin| {
                plugin.name == ACTIVITY || present.pages.contains(&plugin.name.as_str())
            })
            .map(&mut plugin)
            .collect();
        let rest: Vec<_> = rest.into_iter().map(&mut plugin).collect();
        div()
            .flex_shrink_0()
            .flex()
            .gap(px(2.))
            .p(px(3.))
            .rounded(px(12.))
            .bg(rgb(RAISED))
            .children(ahead)
            .when(present.changes, |views| {
                views.child(
                    button(
                        "show-changes".into(),
                        View::Changes,
                        "Changes".into(),
                        Icon::Changes,
                    )
                    .children(changed.filter(|&count| count > 0).map(|count| {
                        div()
                            .debug_selector(|| "changed-count".to_owned())
                            .text_size(px(11.5))
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_color(rgb(ACCENT))
                            .child(count.to_string())
                    }))
                    .on_hint_click(cx.listener(|stage, _, window, cx| {
                        let cwd = stage.cwd.clone();
                        stage.show_changes(cwd, window, cx);
                    })),
                )
            })
            .children(rest)
    }

    /// Opens the menu of the stage's +, with the keyboard in the line at
    /// its top, where a line that is no URL, file or path is searched for.
    pub(super) fn open_menu(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let input = cx.new(LineInput::new);
        let engine = coxd::settings::search();
        let searched = engine.clone();
        let typed = cx.subscribe_in(
            &input,
            window,
            move |stage, input, Submitted, window, cx| {
                let line = input.read(cx).text().to_owned();
                stage.close_menu(cx);
                let typed = typed(&line, stage.folder_for_new());
                stage.open_typed(typed, &searched, Follow::NewTab, window, cx);
            },
        );
        window.focus(&input.focus_handle(cx));
        self.menu = Some(Menu {
            input,
            engine,
            _typed: typed,
        });
        cx.notify();
    }

    fn close_menu(&mut self, cx: &mut Context<Self>) {
        self.menu = None;
        cx.notify();
    }

    /// Opens what the line of Vim's `:open` or `:tabopen` says, sorted as
    /// the menu Vim's `t` opens sorts what is typed in it.
    pub(super) fn open_line(
        &mut self,
        line: &str,
        follow: Follow,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let typed = typed(line, self.folder_for_new());
        self.open_typed(typed, &coxd::settings::search(), follow, window, cx);
    }

    /// Opens `typed`: a page, or the results of a search with `engine`, in the page shown when `follow` says here and a
    /// page is shown, or else on a tab of its own; a file; or a command in
    /// a terminal.
    fn open_typed(
        &mut self,
        typed: Option<Typed>,
        engine: &coxd::settings::SearchEngine,
        follow: Follow,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let url = match typed {
            Some(Typed::Web(address)) => address.url(engine),
            Some(Typed::File(path)) => return self.open_typed_file(path, window, cx),
            Some(Typed::Command(command)) => {
                self.start_terminal(Program::Command(command), window, cx);
                return;
            }
            None => return,
        };
        let shown = self
            .tabs
            .shown()
            .and_then(|tab| tab.content.page())
            .cloned();
        match (follow, shown) {
            (Follow::Here, Some(page)) => page.read(cx).load(&url),
            _ => {
                self.open_tab(&url, true, window, cx);
            }
        }
        self.focus_shown(window, cx);
    }

    /// Opens the file at `path` with the keyboard in its tab. A file that
    /// cannot be read gets a tab all the same, which says why.
    fn open_typed_file(&mut self, path: PathBuf, window: &mut Window, cx: &mut Context<Self>) {
        if self.open_path(&path, None, window, cx).is_err() {
            self.show_file::<Code>(path, "", None, window, cx);
            self.focus_shown(window, cx);
        }
    }

    /// The line at the top of the menu, where the human types a URL, a
    /// file, a command, or words to search for, which says so while it is
    /// empty, and else what Enter does with what is typed.
    fn render_menu_line(menu: &Menu, cwd: &std::path::Path, cx: &App) -> impl IntoElement + use<> {
        let input = &menu.input;
        let text = input.read(cx).text();
        let empty = text.is_empty();
        let said = typed(text, cwd).map(|typed| typed.said(&menu.engine));
        div()
            .px(px(4.))
            .pt(px(4.))
            .pb(px(6.))
            .child(
                div()
                    .debug_selector(|| "stage-menu-line".to_owned())
                    .h(px(32.))
                    .px(px(10.))
                    .flex()
                    .items_center()
                    .gap(px(8.))
                    .rounded(px(VIEW_RADIUS))
                    .bg(rgb(SURFACE))
                    .border_1()
                    .border_color(rgb(ACCENT))
                    .text_size(px(13.))
                    .child(icon(Icon::Search, 13., FAINT))
                    .child(
                        div()
                            .relative()
                            .flex_1()
                            .min_w_0()
                            .child(input.clone())
                            .when(empty, |line| {
                                line.child(
                                    div()
                                        .absolute()
                                        .top_0()
                                        .left_0()
                                        .text_color(rgb(FAINT))
                                        .child(PLACEHOLDER),
                                )
                            }),
                    ),
            )
            .children(said.map(|said| {
                div()
                    .debug_selector(|| "stage-menu-says".to_owned())
                    .px(px(10.))
                    .pt(px(6.))
                    .text_size(px(12.))
                    .text_color(rgb(FAINT))
                    .truncate()
                    .child(said)
            }))
    }

    /// The menu of what the human opens on the stage: the line where they
    /// type a URL, a file, a command or words to search for, then a page, a terminal, a file,
    /// the Android emulator's devices, or, on macOS, other apps' windows.
    fn render_menu(
        menu: &Menu,
        cwd: &std::path::Path,
        cx: &mut Context<Self>,
    ) -> impl IntoElement + use<> {
        let line = Self::render_menu_line(menu, cwd, cx);
        let item = |id: &'static str, label: &'static str, glyph: Icon, key: &'static str| {
            div()
                .id(id)
                .debug_selector(move || id.to_owned())
                .h(px(34.))
                .px(px(10.))
                .flex()
                .items_center()
                .gap(px(10.))
                .rounded(px(VIEW_RADIUS))
                .text_size(px(13.))
                .cursor_pointer()
                .hover(|style| style.bg(rgb(SELECTED)))
                .child(icon(glyph, 15., DIM))
                .child(div().flex_1().child(label))
                .child(div().text_size(px(12.)).text_color(rgb(FAINT)).child(key))
        };
        let close = |stage: &mut Self, cx: &mut Context<Self>| stage.close_menu(cx);
        deferred(
            div()
                .id("stage-menu-items")
                .key_context(MENU_CONTEXT)
                .child(crate::vim::hints::cover())
                .occlude()
                .absolute()
                .top(px(48.))
                .right(px(10.))
                .w(px(260.))
                .p(px(6.))
                .flex()
                .flex_col()
                .bg(rgb(RAISED))
                .rounded(px(14.))
                .stand(OVERLAY)
                .text_color(rgb(FOREGROUND))
                .on_mouse_down_out(cx.listener(move |stage, _, _, cx| close(stage, cx)))
                .on_action(cx.listener(move |stage, _: &CloseMenu, window, cx| {
                    close(stage, cx);
                    stage.focus_shown(window, cx);
                }))
                .child(line)
                .child(
                    item("new-tab", "Web page", Icon::Globe, NEW_PAGE_KEY).on_hint_click(
                        cx.listener(move |stage, _, window, cx| {
                            close(stage, cx);
                            stage.new_tab(window, cx);
                        }),
                    ),
                )
                .child(
                    item("new-terminal", "Terminal", Icon::Terminal, NEW_TERMINAL_KEY)
                        .on_hint_click(cx.listener(move |stage, _, window, cx| {
                            close(stage, cx);
                            stage.new_terminal(window, cx);
                        })),
                )
                .child(
                    item("open-files", "Files", Icon::Files, OPEN_FILE_KEY).on_hint_click(
                        cx.listener(move |stage, _, window, cx| {
                            close(stage, cx);
                            stage.new_files(window, cx);
                        }),
                    ),
                )
                .child(
                    item("android-devices", "Android devices", Icon::Phone, "").on_hint_click(
                        cx.listener(move |stage, _, window, cx| {
                            close(stage, cx);
                            stage.show_devices(window, cx);
                        }),
                    ),
                )
                // Other apps' windows are shown on macOS only.
                .when(cfg!(target_os = "macos"), |menu| {
                    menu.child(
                        item("mac-windows", "Mac windows", Icon::Window, "").on_hint_click(
                            cx.listener(move |stage, _, window, cx| {
                                close(stage, cx);
                                stage.show_windows(window, cx);
                            }),
                        ),
                    )
                }),
        )
        .with_priority(2)
    }
}

/// Counts the files that changed in the project of `cx`'s stage, looks
/// which of the pages of [`OWN`] it has files of, reads the checkouts of
/// its directories, which tell the branch of a tab (see
/// [`crate::workspace::stages::checkouts`]), and counts the chats of the folder that wait
/// for the human, now and then, while the stage is open, for the bar to show "Changes" only in a Git repository, or a
/// project with one among its directories (see
/// [`coxd::project::repositories::of`]), with the count of the files of all of
/// them, each in the checkout its tab of what changed shows (see
/// [`coxd::project::repositories::count`]), "Map" only
/// for a project with one, and the count on "Activity".
pub(super) fn count_changes(cx: &mut Context<Stage>) -> Task<()> {
    cx.spawn(async move |this, cx| {
        loop {
            let Ok(open) = this.read_with(cx, |stage, cx| {
                stage
                    .panel
                    .read(cx)
                    .is_open()
                    .then(|| (stage.cwd.clone(), stage.seen_on_changes(cx)))
            }) else {
                break;
            };
            if let Some((cwd, seen)) = open {
                let project = cwd.clone();
                let (changed, owned, waiting, checkouts) = cx
                    .background_executor()
                    .spawn(async move {
                        let checkouts = crate::workspace::stages::checkouts::read(&cwd);
                        let owned = owned(&cwd);
                        let waiting = super::plugins::activity::waiting(&cwd);
                        let compared = |name: Option<&str>| {
                            let (_, base) = seen
                                .compared
                                .iter()
                                .find(|(named, _)| named.as_deref() == name)?;
                            base.clone()
                        };
                        let changed = coxd::project::repositories::count(
                            &cwd,
                            &seen.checkouts,
                            &seen.branches,
                            &cwd,
                            &compared,
                        )
                        .ok();
                        (changed, owned, waiting, checkouts)
                    })
                    .await;
                let counted = this.update(cx, |stage, cx| {
                    // The list of chats tells a chat's branch from them too.
                    if crate::workspace::stages::checkouts::keep(&project, checkouts, cx) {
                        cx.refresh_windows();
                    }
                    let had = (stage.changed, &stage.owned, stage.waiting);
                    if had != (changed, &owned, waiting) {
                        stage.changed = changed;
                        stage.owned = owned;
                        stage.waiting = waiting;
                        cx.notify();
                    }
                });
                if counted.is_err() {
                    break;
                }
            }
            cx.background_executor().timer(COUNT_EVERY).await;
        }
    })
}

/// A button of a view of the bar, `id`, with its icon, and its `label`
/// beside it when `chosen`, which it is marked as, or else where the
/// mouse rests on it.
fn view_button(
    chosen: bool,
    id: SharedString,
    label: SharedString,
    glyph: Icon,
) -> gpui::Stateful<gpui::Div> {
    div()
        .id(id.clone())
        .debug_selector(move || id.to_string())
        .flex_shrink_0()
        .h(px(VIEW_HEIGHT))
        .min_w(px(VIEW_HEIGHT + 2.))
        .px(px(if chosen { 11. } else { 8. }))
        .flex()
        .justify_center()
        .items_center()
        .gap(px(7.))
        .rounded(px(VIEW_RADIUS))
        .chosen(chosen)
        .text_size(px(13.))
        .cursor_pointer()
        .map(|button| {
            if chosen {
                button.text_color(rgb(FOREGROUND))
            } else {
                button
                    .text_color(rgb(DIM))
                    .hover(|style| style.text_color(rgb(FOREGROUND)))
            }
        })
        .child(icon(glyph, 14., if chosen { FOREGROUND } else { DIM }))
        .map(|button| {
            if chosen {
                button.child(label)
            } else {
                button.tooltip(tip(label))
            }
        })
}

#[cfg(test)]
mod tests {
    use coxd::testing::TempDir;

    use super::{View, owned, shown_of};

    #[test]
    fn a_page_of_the_project_s_own_files_has_a_button_only_with_a_file_or_a_tab_of_it() {
        let project = TempDir::new();
        assert_eq!(owned(&project), [] as [&str; 0]);

        let write = |file: &str, text: &str| {
            let file = project.join(file);
            std::fs::create_dir_all(file.parent().unwrap()).unwrap();
            std::fs::write(file, text).unwrap();
        };
        // A file of evidence alone is no contract.
        write("contracts/order/evidence.json", "{}");
        assert_eq!(owned(&project), [] as [&str; 0]);
        // The Map page shows the traces and the contracts, with no map too.
        write("traces/outage.json", "{}");
        assert_eq!(owned(&project), ["map"]);
        std::fs::remove_file(project.join("traces/outage.json")).unwrap();
        write("contracts/order/contract.json", "{}");
        assert_eq!(owned(&project), ["map"]);
        std::fs::remove_dir_all(project.join("contracts")).unwrap();
        // A folder that declares a map, which is read only once shown.
        write(".ael/kcl.mod", "");
        assert_eq!(owned(&project), ["map"]);

        // A tab of a page shows its button with no file of it, and no
        // other tab does.
        let tabs = [
            View::Changes,
            View::Plugin("wiki".to_owned()),
            View::Plugin("map".to_owned()),
        ];
        assert_eq!(shown_of(&[], &tabs), ["map"]);
        assert_eq!(shown_of(&[], &tabs[..2]), [] as [&str; 0]);
        assert_eq!(shown_of(&["map"], &[]), ["map"]);
    }
}
