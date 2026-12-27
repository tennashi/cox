//! The settings screen: a card over the window, which the gear at the
//! foot of the rail opens, as Command-, does (Control-, off macOS).
//!
//! Down its left is the list of its panes, in groups ([`NAV`]), and
//! beside it the pane chosen there ([`Pane`]), which scrolls on its own.
//! A pane of things to turn on and to run, as the agents and the language
//! servers are, lists them in a column of its own between the two, and
//! shows the one chosen there (see [`registry`]).
//! The screen opens on General, with the keyboard in the input of Cox's
//! home, the folder Cox's own chats work in, which sets what the human
//! typed, a whole path or one from `~`, on Enter or as the keyboard
//! leaves it, and "Choose…" asks for a folder and sets it. Set, the home
//! is kept (see [`coxd::settings::keep_home`]), and the window opens the
//! chats in no project there from then on. Under it on that pane are the
//! folders of the human's workflow and wiki, and of what the agents read
//! (see [`folder`]), on macOS whether coxd starts as the human logs in
//! (see [`login`]), and the rest of what is set of Cox itself (see
//! [`general`]). The other panes are the agents the human runs (see
//! [`agents`]), the MCP servers every agent is handed (see [`mcp`]), the
//! language they read in (see [`translation`]), the language servers of
//! the code tabs (see [`servers`]), the tools Cox reads a repository's
//! map and checks a contract's model with (see [`tools`]), whether the
//! keys work as in Vim (see [`keys`]) with the engine the stage searches
//! with (see [`search`]), whether coxd serves the phone its page, with
//! the code a phone pairs with (see [`phone`]), which Android SDK and
//! virtual devices the stage runs (see [`android`]), and the other
//! machines whose Cox may run chats for this one (see [`machines`]).
//!
//! Every pane's part of the screen lives while the screen is open,
//! whichever shows, so that what the human typed on one is kept as the
//! screen closes, and each follows `settings.json` as it changes.
//! A pane says little: what a setting is called, its control, and a
//! line only when the human has something to do or something failed
//! (see [`form`]).
//! What the screen says the human selects, copies and translates (see
//! [`words`]).
//! Escape, the ×, or a click beside the card closes it, keeping what
//! the inputs hold that is not kept yet.

mod agents;
mod android;
mod folder;
mod form;
mod general;
mod keys;
#[cfg(target_os = "macos")]
mod login;
mod machines;
mod mcp;
mod phone;
mod registry;
mod search;
mod servers;
mod tools;
mod translation;
mod words;

use crate::ui::depth::Stand as _;
use coxd::reading::theme::OVERLAY;
use std::path::PathBuf;

use gpui::{
    AnyElement, App, Context, Entity, EventEmitter, FocusHandle, Focusable, FontWeight, KeyBinding,
    MouseButton, PathPromptOptions, ScrollHandle, Subscription, Window, actions, div, point,
    prelude::*, px, rgb,
};

use self::agents::AgentsSection;
use self::android::AndroidSection;
use self::folder::FolderField;
use self::form::Tone;
use self::general::GeneralSection;
use self::keys::KeysSection;
#[cfg(target_os = "macos")]
use self::login::LoginSection;
use self::machines::MachinesSection;
pub use self::mcp::Asked;
use self::mcp::McpSection;
use self::phone::PhoneSection;
pub use self::phone::{PhoneChanged, UnpairPhones};
use self::search::SearchSection;
use self::servers::ServersSection;
use self::tools::ToolsSection;
use self::translation::TranslationSection;
use self::words::Words;
use crate::ui::controls::button::{INPUT_HEIGHT, Kind, button};
use crate::ui::icons::{Icon, icon};
use crate::ui::input::{Blurred, LineInput, Submitted};
use crate::ui::{Copy, card};
use crate::vim::Move;
use crate::vim::hints::Hinted as _;
use coxd::host::home::home;
use coxd::host::paths::shortened;
use coxd::reading::theme::{
    ACCENT, ACCENT_GROUND, BORDER, BUTTON, BUTTON_HOVER, DIM, DISABLED, FAILED, FAINT, FOREGROUND,
    HOVER, SELECTED,
};

actions!(
    cox,
    [
        /// Opens the settings screen.
        OpenSettings,
        /// Closes the settings screen.
        CloseSettings,
    ]
);

/// The key context of the settings screen.
pub(crate) const KEY_CONTEXT: &str = "Settings";

/// How wide the card is, where the window has the room.
const WIDTH: f32 = 1080.;

/// How tall the card is, where the window has the room.
const HEIGHT: f32 = 680.;

/// How wide the list of the panes is.
const NAV_WIDTH: f32 = 200.;

/// A pane of the screen: what the list down its left chooses among.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Pane {
    /// Cox itself: its folders, and what else is set of it.
    General,
    /// The agents the human runs.
    Agents,
    /// The MCP servers every agent is handed.
    Mcp,
    /// The language the human reads in, and what translates into it.
    Translation,
    /// The language servers of the code tabs.
    Servers,
    /// The tools Cox runs beside them, as `ael` and `java`.
    Tools,
    /// Vim's keys, and the engine the stage searches with.
    Keys,
    /// The page a phone follows the chats on.
    Phone,
    /// The Android SDK and the virtual devices the stage runs.
    Android,
    /// The other machines whose Cox may run chats for this one.
    Machines,
}

/// A pane as the list names it.
struct Item {
    pane: Pane,
    /// What a test finds it in the list by, after `settings-nav-`.
    id: &'static str,
    /// What the list and the head of the pane call it.
    title: &'static str,
}

/// The list of the panes, by group, down the screen: what [`Pane`]
/// there is to choose, and what each is called. A pane is added as a
/// row here and what [`SettingsView::render_pane`] draws of it.
const NAV: &[(&str, &[Item])] = &[
    (
        "COX",
        &[Item {
            pane: Pane::General,
            id: "general",
            title: "General",
        }],
    ),
    (
        "AGENTS",
        &[
            Item {
                pane: Pane::Agents,
                id: "agents",
                title: "Agents",
            },
            Item {
                pane: Pane::Mcp,
                id: "mcp",
                title: "MCP servers",
            },
            Item {
                pane: Pane::Translation,
                id: "translation",
                title: "Translation",
            },
        ],
    ),
    (
        "CODE",
        &[
            Item {
                pane: Pane::Servers,
                id: "servers",
                title: "Language servers",
            },
            Item {
                pane: Pane::Tools,
                id: "tools",
                title: "Tools",
            },
        ],
    ),
    (
        "STAGE",
        &[Item {
            pane: Pane::Keys,
            id: "keys",
            title: "Keys & search",
        }],
    ),
    (
        "DEVICES",
        &[
            Item {
                pane: Pane::Phone,
                id: "phone",
                title: "Phone",
            },
            Item {
                pane: Pane::Android,
                id: "android",
                title: "Android",
            },
            Item {
                pane: Pane::Machines,
                id: "machines",
                title: "Machines",
            },
        ],
    ),
];

impl Pane {
    /// What the list and the head of the pane call it.
    #[must_use]
    pub fn title(self) -> &'static str {
        NAV.iter()
            .flat_map(|(_, items)| items.iter())
            .find(|item| item.pane == self)
            .map_or("", |item| item.title)
    }
}

/// Binds the keys that close the screen and copy what is selected of it.
/// The window binds the one that opens it.
pub fn bind_keys(cx: &mut App) {
    cx.bind_keys([
        KeyBinding::new("escape", CloseSettings, Some(KEY_CONTEXT)),
        KeyBinding::new("secondary-c", Copy, Some(KEY_CONTEXT)),
    ]);
}

/// The human set the home to this folder, which is kept.
pub struct HomeChanged(pub PathBuf);

/// The human closed the screen.
pub struct Dismissed;

pub struct SettingsView {
    /// The pane shown.
    pane: Pane,
    /// The home the window has now.
    home: PathBuf,
    /// Whether `--home` gave the home, for this run, ahead of the
    /// setting, and the human has not set it since.
    given: bool,
    input: Entity<LineInput>,
    /// Why what the human typed is not the home: it is no folder, or
    /// it could not be kept.
    failed: Option<String>,
    workflow: Entity<FolderField>,
    wiki: Entity<FolderField>,
    raw: Entity<FolderField>,
    general: Entity<GeneralSection>,
    agents: Entity<AgentsSection>,
    mcp: Entity<McpSection>,
    servers: Entity<ServersSection>,
    tools: Entity<ToolsSection>,
    translation: Entity<TranslationSection>,
    keys: Entity<KeysSection>,
    search: Entity<SearchSection>,
    phone: Entity<PhoneSection>,
    android: Entity<AndroidSection>,
    machines: Entity<MachinesSection>,
    #[cfg(target_os = "macos")]
    login: Entity<LoginSection>,
    /// What the screen says, as the human selects it.
    words: Words,
    /// What has the keyboard while the human selects the words.
    focus: FocusHandle,
    /// How far down the pane shown is scrolled.
    scroll: ScrollHandle,
    _subscriptions: [Subscription; 12],
}

impl SettingsView {
    /// The screen of the window whose own chats work in `home`, which
    /// `--home` gave when `given` says so, on its General pane.
    pub fn new(home: PathBuf, given: bool, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let input = cx.new(|cx| {
            let mut input = LineInput::new(cx);
            input.set_text(&shortened(&home), cx);
            input.set_placeholder("~/cox", cx);
            input
        });
        let words = Words::default();
        let phone = cx.new(|cx| PhoneSection::new(words.clone(), cx));
        let mcp = cx.new(|cx| McpSection::new(words.clone(), cx));
        let agents = cx.new(|cx| AgentsSection::new(words.clone(), cx));
        let servers = cx.new(|cx| ServersSection::new(words.clone(), cx));
        let tools = cx.new(|cx| ToolsSection::new(words.clone(), cx));
        let android = cx.new(|cx| AndroidSection::new(words.clone(), cx));
        let machines = cx.new(|cx| MachinesSection::new(words.clone(), cx));
        let translation = cx.new(|cx| TranslationSection::new(words.clone(), cx));
        let subscriptions = [
            cx.subscribe_in(&input, window, |view, _, Submitted, _, cx| {
                view.submit(cx);
            }),
            cx.subscribe_in(&input, window, |view, _, Blurred, _, cx| {
                view.keep_typed(cx);
            }),
            cx.subscribe(&phone, |_, _, UnpairPhones, cx| cx.emit(UnpairPhones)),
            cx.subscribe(&phone, |_, _, PhoneChanged, cx| cx.emit(PhoneChanged)),
            cx.subscribe(&mcp, |_, _, Asked(ask), cx| cx.emit(Asked(ask.clone()))),
            // The list says whether the phone's page is on.
            cx.observe(&phone, |_, _, cx| cx.notify()),
            // And whether an emulator is found.
            cx.observe(&android, |_, _, cx| cx.notify()),
            // The screen draws the lists of these panes.
            cx.observe(&agents, |_, _, cx| cx.notify()),
            cx.observe(&servers, |_, _, cx| cx.notify()),
            cx.observe(&tools, |_, _, cx| cx.notify()),
            cx.observe(&machines, |_, _, cx| cx.notify()),
            // And says whether what translates is ready.
            cx.observe(&translation, |_, _, cx| cx.notify()),
        ];
        let folder = |key, label, fallback, cx: &mut Context<Self>| {
            let words = words.clone();
            cx.new(|cx| FolderField::new(key, label, Some(fallback), words, cx))
        };
        Self {
            pane: Pane::General,
            home,
            given,
            input,
            failed: None,
            workflow: folder(
                "workflow",
                "Workflow",
                coxd::settings::Folder::Workflow.in_home(),
                cx,
            ),
            wiki: folder("wiki", "Wiki", coxd::settings::Folder::Wiki.in_home(), cx),
            raw: folder("raw", "Raw", coxd::settings::raw_in_home(), cx),
            general: cx.new(|cx| GeneralSection::new(words.clone(), cx)),
            agents,
            mcp,
            servers,
            tools,
            translation,
            keys: cx.new(|_| KeysSection::new(words.clone())),
            search: cx.new(|cx| SearchSection::new(words.clone(), cx)),
            phone,
            android,
            machines,
            #[cfg(target_os = "macos")]
            login: cx.new(|cx| LoginSection::new(words.clone(), cx)),
            words,
            focus: cx.focus_handle(),
            scroll: ScrollHandle::new(),
            _subscriptions: subscriptions,
        }
    }

    /// The pane shown.
    #[must_use]
    pub fn pane(&self) -> Pane {
        self.pane
    }

    /// Shows `pane`, from its top, with the keyboard on what it says.
    fn show(&mut self, pane: Pane, window: &mut Window, cx: &mut Context<Self>) {
        if self.pane != pane {
            self.pane = pane;
            self.scroll.set_offset(point(px(0.), px(0.)));
            // The input that had the keyboard may be of the pane that
            // goes, and the screen keeps the keys.
            window.focus(&self.focus);
            cx.notify();
        }
    }

    /// The agents the screen lists.
    #[must_use]
    pub fn agents(&self) -> &Entity<AgentsSection> {
        &self.agents
    }

    /// Every phone is unpaired, as the human asked, unless `failed` says
    /// why not.
    pub fn phones_unpaired(&mut self, failed: Option<String>, cx: &mut Context<Self>) {
        self.phone
            .update(cx, |phone, cx| phone.unpaired(failed, cx));
    }

    /// coxd made the phone's page as the settings say, as the human
    /// turned it on or off: served, `on`, or not, with the ports of the
    /// tailnet that hand it out no more, `unserved`, unless `failed` says
    /// why it is not as they say.
    pub fn phone_made(
        &mut self,
        on: bool,
        unserved: Vec<u16>,
        failed: Option<String>,
        cx: &mut Context<Self>,
    ) {
        self.phone
            .update(cx, |phone, cx| phone.made(on, unserved, failed, cx));
    }

    /// Takes in how every MCP server stands, as coxd tells it.
    pub fn mcp_stands(&mut self, stands: Vec<coxd::programs::mcp::Row>, cx: &mut Context<Self>) {
        self.mcp.update(cx, |mcp, cx| mcp.stand(stands, cx));
    }

    /// Reads the settings again, as another program changed them.
    pub fn reread(&mut self, cx: &mut Context<Self>) {
        self.workflow.update(cx, FolderField::reread);
        self.wiki.update(cx, FolderField::reread);
        self.raw.update(cx, FolderField::reread);
        self.general.update(cx, GeneralSection::reread);
        self.agents.update(cx, AgentsSection::reread);
        self.mcp.update(cx, McpSection::reread);
        self.servers.update(cx, ServersSection::reread);
        self.tools.update(cx, ToolsSection::reread);
        self.translation.update(cx, TranslationSection::reread);
        self.keys.update(cx, KeysSection::reread);
        self.search.update(cx, SearchSection::reread);
        self.phone.update(cx, PhoneSection::reread);
        self.android.update(cx, AndroidSection::reread);
        self.machines.update(cx, MachinesSection::reread);
    }

    /// What the screen shows past the home and the agents, a line each, for
    /// `cox --inspect state`: the pane shown first, then every pane's
    /// part, whichever shows.
    #[must_use]
    pub fn described(&self, cx: &App) -> Vec<String> {
        let mut lines = vec![
            format!("Pane: {}", self.pane.title()),
            format!(
                "Workflow input holding {:?}",
                self.workflow.read(cx).text(cx)
            ),
            format!("Wiki input holding {:?}", self.wiki.read(cx).text(cx)),
            format!("Raw input holding {:?}", self.raw.read(cx).text(cx)),
        ];
        lines.extend(self.general.read(cx).described(cx));
        lines.extend(self.mcp.read(cx).described(cx));
        lines.extend(self.servers.read(cx).described(cx));
        lines.extend(self.tools.read(cx).described(cx));
        lines.extend(self.translation.read(cx).described(cx));
        lines.push(self.keys.read(cx).described());
        lines.push(self.search.read(cx).described(cx));
        lines.push(self.phone.read(cx).described());
        lines.extend(self.android.read(cx).described());
        lines.extend(self.machines.read(cx).described());
        #[cfg(target_os = "macos")]
        lines.push(self.login.read(cx).described());
        lines
    }

    /// Keeps what the screen holds that is not kept yet, as it closes.
    pub fn save_all(&mut self, cx: &mut Context<Self>) {
        self.keep_typed(cx);
        self.workflow.update(cx, FolderField::keep_typed);
        self.wiki.update(cx, FolderField::keep_typed);
        self.raw.update(cx, FolderField::keep_typed);
        self.general.update(cx, GeneralSection::keep_typed);
        self.agents.update(cx, AgentsSection::save_all);
        self.mcp.update(cx, McpSection::save_all);
        self.servers.update(cx, ServersSection::save_all);
        self.tools.update(cx, ToolsSection::save_all);
        self.translation.update(cx, TranslationSection::save_all);
        self.search.update(cx, SearchSection::keep_typed);
        self.phone.update(cx, PhoneSection::keep_typed);
        self.machines.update(cx, MachinesSection::save_all);
    }

    /// The input of the home's folder.
    #[must_use]
    pub fn input(&self) -> &Entity<LineInput> {
        &self.input
    }

    /// What has the keyboard while the human selects what the screen says.
    #[must_use]
    pub fn words_focus(&self) -> &FocusHandle {
        &self.focus
    }

    /// What the human selected of what the screen says.
    #[must_use]
    pub fn selected(&self) -> String {
        self.words.selected()
    }

    /// Sets the home to the folder the input names, when it is not the
    /// home already, as when the keyboard leaves the input.
    fn keep_typed(&mut self, cx: &mut Context<Self>) {
        if self.input.read(cx).text().trim() != shortened(&self.home) {
            self.submit(cx);
        }
    }

    /// Sets the home to the folder the input names, if it names one.
    fn submit(&mut self, cx: &mut Context<Self>) {
        let text = self.input.read(cx).text().to_owned();
        match coxd::settings::folder_of(&text, home().as_deref()) {
            Ok(folder) => self.set(folder, cx),
            Err(why) => self.fail(why.to_owned(), cx),
        }
    }

    /// Sets the home to `folder`, and keeps it.
    fn set(&mut self, folder: PathBuf, cx: &mut Context<Self>) {
        if let Err(error) = coxd::settings::keep_home(&folder) {
            tracing::error!("the home is not kept: {error:#}");
            self.fail(format!("Cox cannot keep it: {error:#}"), cx);
            return;
        }
        let shown = shortened(&folder);
        self.input
            .update(cx, |input, cx| input.set_text(&shown, cx));
        self.home.clone_from(&folder);
        self.given = false;
        // The folders the settings name none of are the new home's.
        self.workflow.update(cx, |field, cx| {
            field.set_fallback(coxd::settings::Folder::Workflow.in_home(), cx);
        });
        self.wiki.update(cx, |field, cx| {
            field.set_fallback(coxd::settings::Folder::Wiki.in_home(), cx);
        });
        self.raw.update(cx, |field, cx| {
            field.set_fallback(coxd::settings::raw_in_home(), cx);
        });
        self.failed = None;
        cx.notify();
        cx.emit(HomeChanged(folder));
    }

    fn fail(&mut self, why: String, cx: &mut Context<Self>) {
        self.failed = Some(why);
        cx.notify();
    }

    /// Asks the human for a folder, and sets the home to it.
    fn choose(window: &mut Window, cx: &mut Context<Self>) {
        let chosen = cx.prompt_for_paths(PathPromptOptions {
            files: false,
            directories: true,
            multiple: false,
            prompt: Some("Choose".into()),
        });
        cx.spawn_in(window, async move |this, cx| {
            let folder = match chosen.await {
                Ok(Ok(Some(mut paths))) if !paths.is_empty() => paths.swap_remove(0),
                Ok(Err(error)) => {
                    tracing::error!("no folder chosen: {error:#}");
                    return;
                }
                _ => return,
            };
            this.update(cx, |view, cx| view.set(folder, cx)).ok();
        })
        .detach();
    }

    /// The card's heading, with the × that closes it.
    fn render_header(cx: &mut Context<Self>) -> impl IntoElement + use<> {
        div()
            .flex_shrink_0()
            .px(px(22.))
            .py(px(14.))
            .flex()
            .items_center()
            .border_b_1()
            .border_color(rgb(BORDER))
            .child(
                div()
                    .flex_1()
                    .text_size(px(16.))
                    .font_weight(FontWeight::SEMIBOLD)
                    .child("Settings"),
            )
            .child(
                div()
                    .id("close-settings")
                    .debug_selector(|| "close-settings".to_owned())
                    .size(px(26.))
                    .flex()
                    .items_center()
                    .justify_center()
                    .rounded(px(8.))
                    .cursor_pointer()
                    .hover(|style| style.bg(rgb(HOVER)))
                    .child(icon(Icon::Close, 14., FAINT))
                    .on_hint_click(cx.listener(|_, _, _, cx| cx.emit(Dismissed))),
            )
    }

    /// The button that asks for a folder.
    fn render_choose(cx: &mut Context<Self>) -> impl IntoElement + use<> {
        button(
            "choose-home",
            div()
                .flex()
                .items_center()
                .gap_2()
                .child(icon(Icon::Folder, 14., DIM))
                .child("Choose…"),
            Kind::Plain,
        )
        .h(px(INPUT_HEIGHT))
        .on_hint_click(cx.listener(|_, _, window, cx| Self::choose(window, cx)))
    }
}

impl EventEmitter<HomeChanged> for SettingsView {}
impl EventEmitter<Dismissed> for SettingsView {}
impl EventEmitter<UnpairPhones> for SettingsView {}
impl EventEmitter<PhoneChanged> for SettingsView {}
impl EventEmitter<Asked> for SettingsView {}

impl Focusable for SettingsView {
    /// The input, which has the keyboard while the screen is open.
    fn focus_handle(&self, cx: &App) -> FocusHandle {
        self.input.focus_handle(cx)
    }
}

impl SettingsView {
    /// The list of the panes, by group, the one shown lit.
    fn render_nav(&self, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let phone_on = self.phone.read(cx).on();
        let no_emulator = self.android.read(cx).lacks_emulator();
        let no_translator = self.translation.read(cx).asks(cx);
        let server_asks = self.mcp.read(cx).asks();
        let mut nav = div()
            .id("settings-nav")
            .debug_selector(|| "settings-nav".to_owned())
            .flex_shrink_0()
            .w(px(NAV_WIDTH))
            .h_full()
            .overflow_y_scroll()
            .px(px(10.))
            .py_3()
            .flex()
            .flex_col()
            .border_r_1()
            .border_color(rgb(BORDER));
        for (at, (group, items)) in NAV.iter().enumerate() {
            nav = nav.child(
                div()
                    .px(px(10.))
                    .pb_1()
                    .when(at > 0, gpui::Styled::pt_3)
                    .text_size(px(10.5))
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_color(rgb(DISABLED))
                    .child(*group),
            );
            for item in *items {
                let (pane, id) = (item.pane, item.id);
                let shown = pane == self.pane;
                let stands = match pane {
                    Pane::Phone => Some(if phone_on { Tone::Well } else { Tone::Off }),
                    Pane::Android if no_emulator => Some(Tone::Asks),
                    Pane::Translation if no_translator => Some(Tone::Asks),
                    Pane::Mcp if server_asks => Some(Tone::Asks),
                    _ => None,
                };
                let stands = stands.map(|tone| {
                    form::dot(tone).debug_selector(move || format!("settings-nav-{id}-dot"))
                });
                nav = nav.child(
                    div()
                        .id(("settings-nav", pane as usize))
                        .debug_selector(move || format!("settings-nav-{id}"))
                        .flex_shrink_0()
                        .h(px(32.))
                        .px(px(10.))
                        .flex()
                        .items_center()
                        .gap_2()
                        .rounded(px(8.))
                        .text_size(px(13.))
                        .text_color(rgb(if shown { FOREGROUND } else { DIM }))
                        .cursor_pointer()
                        .map(|row| {
                            if shown {
                                row.bg(rgb(SELECTED))
                            } else {
                                row.hover(|style| style.bg(rgb(HOVER)))
                            }
                        })
                        .child(div().flex_1().min_w_0().truncate().child(item.title))
                        .children(stands)
                        .on_hint_click(
                            cx.listener(move |view, _, window, cx| view.show(pane, window, cx)),
                        ),
                );
            }
        }
        nav
    }

    /// What the line under the home's input says, and in which color: why
    /// what was typed is not the home, or that `--home` stands for this
    /// run.
    fn told(&self) -> Option<(&str, u32)> {
        match &self.failed {
            Some(why) => Some((why, FAILED)),
            None => self
                .given
                .then_some(("--home sets the home for this run.", FAINT)),
        }
    }

    /// The row of the home's folder, with what its line says.
    fn render_home(
        &self,
        words: &mut words::Part,
        window: &Window,
        cx: &mut Context<Self>,
    ) -> impl IntoElement + use<> {
        let focused = self.input.focus_handle(cx).is_focused(window);
        let control = div()
            .flex_1()
            .min_w_0()
            .flex()
            .items_center()
            .gap_2()
            .child(form::framed(&self.input, focused).debug_selector(|| "home-input".to_owned()))
            .child(Self::render_choose(cx));
        form::rows()
            .child(form::row("Home", control))
            .children(self.told().map(|(told, color)| {
                form::under(words.note(told, color)).debug_selector(|| "home-told".to_owned())
            }))
    }

    /// What the pane shown holds, under its head.
    fn render_pane(
        &self,
        words: &mut words::Part,
        window: &Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        match self.pane {
            Pane::General => {
                #[cfg(target_os = "macos")]
                let login = Some(self.login.clone());
                #[cfg(not(target_os = "macos"))]
                let login = None::<gpui::Div>;
                form::rows()
                    .child(self.render_home(words, window, cx))
                    .child(self.workflow.clone())
                    .child(self.wiki.clone())
                    .child(self.raw.clone())
                    .child(form::rule())
                    .children(login)
                    .child(self.general.clone())
                    .into_any_element()
            }
            Pane::Agents => self.agents.clone().into_any_element(),
            Pane::Mcp => self.mcp.clone().into_any_element(),
            Pane::Translation => self.translation.clone().into_any_element(),
            Pane::Servers => self.servers.clone().into_any_element(),
            Pane::Tools => self.tools.clone().into_any_element(),
            Pane::Keys => form::rows()
                .child(self.keys.clone())
                .child(self.search.clone())
                .into_any_element(),
            Pane::Phone => self.phone.clone().into_any_element(),
            Pane::Android => self.android.clone().into_any_element(),
            Pane::Machines => self.machines.clone().into_any_element(),
        }
    }
}

impl Render for SettingsView {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        // The sections write their words after the screen's, as they
        // render after it.
        self.words.start();
        let mut words = self.words.part();
        // A pane with a list of its own heads its detail itself.
        let list = match self.pane {
            Pane::Agents => Some(self.agents.update(cx, |agents, cx| agents.list(window, cx))),
            Pane::Servers => Some(
                self.servers
                    .update(cx, |servers, cx| servers.list(window, cx)),
            ),
            Pane::Tools => Some(self.tools.update(cx, |tools, cx| tools.list(window, cx))),
            Pane::Machines => Some(
                self.machines
                    .update(cx, |machines, cx| machines.list(window, cx)),
            ),
            Pane::Translation => Some(
                self.translation
                    .update(cx, |translation, cx| translation.list(window, cx)),
            ),
            Pane::Mcp => Some(self.mcp.update(cx, |mcp, cx| mcp.list(window, cx))),
            Pane::General | Pane::Keys | Pane::Phone | Pane::Android => None,
        };
        let title = list.is_none().then(|| words.title(self.pane.title()));
        let content = self.render_pane(&mut words, window, cx);
        let pane = self.words.selectable(
            div()
                .id(("settings-pane", self.pane as usize))
                .debug_selector(|| "settings-pane".to_owned())
                .flex_1()
                .min_w_0()
                .h_full()
                .overflow_y_scroll()
                .track_scroll(&self.scroll)
                .px(px(22.))
                .pt(px(18.))
                .pb(px(26.))
                .flex()
                .flex_col()
                .gap(px(14.)),
            &self.focus,
        );
        card()
            .id("settings")
            .debug_selector(|| "settings".to_owned())
            .key_context(KEY_CONTEXT)
            .occlude()
            .w(px(WIDTH))
            .max_w_full()
            .h(px(HEIGHT))
            .max_h_full()
            .flex()
            .flex_col()
            .stand(OVERLAY)
            // A click on the card stays there, not closing it.
            .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
            .on_action(cx.listener(|_, _: &CloseSettings, _, cx| cx.emit(Dismissed)))
            .on_action(cx.listener(|view, motion: &Move, window, cx| {
                motion.scroll(&view.scroll, window.line_height());
                cx.notify();
            }))
            .child(Self::render_header(cx))
            .child(
                div()
                    .flex_1()
                    .min_h_0()
                    .flex()
                    .child(self.render_nav(cx))
                    .children(list)
                    .child(pane.children(title).child(content)),
            )
    }
}

/// A chip that chooses among a setting's choices, lit when it is chosen.
fn chip(id: String, label: String, chosen: bool) -> gpui::Stateful<gpui::Div> {
    let selector = id.clone();
    div()
        .id(gpui::SharedString::from(id))
        .debug_selector(move || selector.clone())
        .h(px(28.))
        .px_3()
        .flex()
        .items_center()
        .rounded_full()
        .text_size(px(12.))
        .border_1()
        .border_color(rgb(if chosen { ACCENT } else { BORDER }))
        .bg(rgb(if chosen { ACCENT_GROUND } else { BUTTON }))
        .text_color(rgb(if chosen { ACCENT } else { FOREGROUND }))
        .when(!chosen, |chip| {
            chip.cursor_pointer()
                .hover(|style| style.bg(rgb(BUTTON_HOVER)))
        })
        .child(label)
}
