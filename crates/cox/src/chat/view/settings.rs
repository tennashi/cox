//! The agent of a chat and the settings of its session, on one pill,
//! which the window shows under the head of the chat's panel, and, for
//! the standing thread, under the head of its float: a
//! dot in the accent, the agent's name, then what each setting is set
//! to, as the agent names them. A click on the
//! pill opens a list of the agent and the settings, each a row that names
//! it and what it is set to; a click on a row shows, in the list's place,
//! what it can be set to, under the groups the agent puts them in, with
//! the one it is set to marked, and a line back to the rows, which says
//! at its right what choosing does to the conversation (see
//! [`Menu::switch`]). A click on
//! one sets it; a click anywhere else, the pill too, closes the list. The
//! agent comes first, listing the agents the chat can talk to, those of
//! the ACP Registry under its name, and is chosen only while no turn
//! runs. Right of the pill, what the chat's agent spent shows, once it
//! told any of it.

use std::fmt::Write as _;

use gpui::{
    AnchoredPositionMode, AnyElement, Context, ElementId, Focusable as _, FontWeight,
    MouseDownEvent, anchored, deferred, div, point, prelude::*, px, rgb, rgba,
};

use cox_core::settings::{Choice, Setting};

use super::ChatView;
use crate::ui::ellipsis::ellipsis;
use crate::ui::menu::{ROW_HEIGHT, ROW_RADIUS};
use crate::vim::hints::Hinted as _;
use cox_acp::Microdollars;
use coxd::agents::{Program, REGISTRY_GROUP};
use coxd::chat::conversation::State;
use coxd::chat::spent::Spent;
use coxd::theme::{BORDER, BUTTON, DIM, FAINT, FOREGROUND, SELECTED, SURFACE, chat_color};

/// How wide the list of a setting's choices is.
const CHOICES_WIDTH: f32 = 260.;

/// How tall the list of a setting's choices grows before it scrolls.
const CHOICES_HEIGHT: f32 = 360.;

/// How tall the pill is, which the list opens under.
pub const PILL_HEIGHT: f32 = 32.;

/// How tall the line of what the settings are set to is, in the pill.
const SUMMARY_HEIGHT: f32 = 18.;

/// What the list under the pill shows, while it is open.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Menu {
    /// The rows of the agent and the settings.
    Rows,
    /// What the agent the chat talks to can be.
    Agent,
    /// A setting of the session, by its place in the conversation's
    /// settings.
    Setting(usize),
}

impl Menu {
    /// What choosing from the list does to the conversation, in a label:
    /// another agent goes on in a session of its own, told the
    /// conversation so far, and a setting is set on the session that
    /// runs.
    fn switch(self) -> Option<&'static str> {
        match self {
            Self::Rows => None,
            Self::Agent => Some("New session"),
            Self::Setting(_) => Some("Same session"),
        }
    }
}

/// How the list under the pill comes to lie over what is drawn after the
/// pill.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Over {
    /// Drawn after the window's parts.
    Deferred,
    /// Drawn where the pill is, by one that draws the pill last: what is
    /// itself drawn after the window's parts, as the standing thread's
    /// float, can defer nothing more.
    InPlace,
}

impl ChatView {
    /// The pill of the agent and the settings of the session, with the
    /// list under it while it is open, laid as `over` says, when there is
    /// anything to show.
    pub fn render_settings(&self, over: Over, cx: &mut Context<Self>) -> Option<AnyElement> {
        let agent = self.agent_setting();
        let settings = self.conversation.settings();
        if agent.is_none() && settings.is_empty() {
            return None;
        }
        let idle = matches!(self.conversation.state(), State::Idle | State::Closed);
        let open = self.setting_open;
        let color = chat_color(self.key);
        let pill = div()
            .id("settings")
            .debug_selector(|| "settings".to_owned())
            .h(px(PILL_HEIGHT))
            .flex()
            .items_center()
            // In a narrow window the pill gives way, down to the agent's
            // name.
            .min_w_0()
            .overflow_hidden()
            .gap(px(8.))
            .px(px(12.))
            .rounded_full()
            .border_1()
            .border_color(rgb(BORDER))
            .bg(rgb(SURFACE))
            .text_size(px(13.))
            .cursor_pointer()
            .hover(|style| style.bg(rgb(BUTTON)))
            .when(open.is_some(), |pill| pill.bg(rgb(BUTTON)))
            .child(
                // A dot in the chat's color, as its agent's tabs on the
                // stage are, in a faint ring of it.
                div()
                    .flex_shrink_0()
                    .size(px(11.))
                    .flex()
                    .items_center()
                    .justify_center()
                    .rounded_full()
                    .bg(rgba(color << 8 | 0x1e))
                    .child(div().size(px(7.)).rounded_full().bg(rgb(color))),
            )
            .children(agent.is_some().then(|| {
                div()
                    .flex_shrink_0()
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_color(rgb(FOREGROUND))
                    .child(self.agent_name())
            }))
            .children(summary(settings))
            .on_hint_mouse_down(cx.listener(|view, event: &MouseDownEvent, window, cx| {
                // The press that closed the list, on the pill, leaves
                // it closed.
                let closed = view.setting_closed_at.take() == Some(event.position);
                view.setting_open = (!closed && view.setting_open.is_none()).then_some(Menu::Rows);
                // The keyboard stays in the input, as the window would
                // take it otherwise.
                window.focus(&view.input.focus_handle(cx));
                window.prevent_default();
                cx.notify();
            }));
        let list = open.map(|menu| match menu {
            Menu::Rows => {
                let mut rows: Vec<AnyElement> = agent
                    .iter()
                    .map(|agent| Self::render_row(Menu::Agent, agent, idle, cx))
                    .collect();
                for (index, setting) in settings.iter().enumerate() {
                    rows.push(Self::render_row(Menu::Setting(index), setting, true, cx));
                }
                Self::render_list(rows, cx)
            }
            Menu::Agent => match &agent {
                Some(agent) => Self::render_choices(menu, agent, cx),
                None => Self::render_list(Vec::new(), cx),
            },
            Menu::Setting(index) => match settings.get(index) {
                Some(setting) => Self::render_choices(menu, setting, cx),
                None => Self::render_list(Vec::new(), cx),
            },
        });
        let pill = div()
            .min_w_0()
            .flex()
            .flex_col()
            .child(pill)
            .children(list.map(|list| {
                // Under the pill, kept in the window, which takes it
                // left of the pill at the window's right edge.
                let list = anchored()
                    .position_mode(AnchoredPositionMode::Local)
                    .position(point(px(0.), px(PILL_HEIGHT + 4.)))
                    .snap_to_window()
                    .child(list);
                match over {
                    Over::Deferred => deferred(list).with_priority(2).into_any_element(),
                    Over::InPlace => list.into_any_element(),
                }
            }));
        Some(
            div()
                .w_full()
                .min_w_0()
                .flex()
                .items_center()
                .gap(px(8.))
                .child(pill)
                .child(div().flex_1())
                .children(self.render_spent())
                .into_any_element(),
        )
    }

    /// What the chat's agent spent, right of the pill, once it told any
    /// of it: the cost of the chat's sessions, and how full the context
    /// is, with the tokens of its turns when the mouse is over it.
    fn render_spent(&self) -> Option<impl IntoElement + use<>> {
        let spent = self.row.spent.as_ref()?;
        let shown = shown_spent(spent)?;
        Some(
            div()
                .id("spent")
                .debug_selector(|| "spent".to_owned())
                .flex_shrink_0()
                .text_size(px(12.))
                .text_color(rgb(FAINT))
                .child(shown)
                .tooltip(crate::ui::tip(spent_said(spent))),
        )
    }

    /// What the list under the pill says choosing from it does to the
    /// conversation, while it lists what the agent or a setting can be.
    pub fn switch_says(&self) -> Option<&'static str> {
        self.setting_open.and_then(Menu::switch)
    }

    /// The agent the chat talks to, as a setting whose choices are the
    /// agents it can talk to, when it can choose.
    fn agent_setting(&self) -> Option<Setting> {
        let agents = self.agents.as_ref()?;
        let choices = agents
            .all()
            .into_iter()
            .map(|known| Choice {
                id: known.id,
                name: known.name,
                description: program_said(known.program),
                group: known.listed.then(|| REGISTRY_GROUP.to_owned()),
            })
            .collect();
        Some(Setting {
            id: "agent".to_owned(),
            name: "Agent".to_owned(),
            description: None,
            category: None,
            value: self.row.agent.clone(),
            choices,
        })
    }

    /// The row of `setting`, which `menu` says which it is, naming it and
    /// what it is set to, which shows its choices. A row not `enabled`
    /// shows nothing.
    fn render_row(
        menu: Menu,
        setting: &Setting,
        enabled: bool,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let (id, selector) = match menu {
            Menu::Setting(index) => (
                ElementId::NamedInteger("setting".into(), index as u64),
                format!("setting-{index}"),
            ),
            Menu::Agent | Menu::Rows => (ElementId::Name("agent".into()), "agent".to_owned()),
        };
        div()
            .id(id)
            .debug_selector(move || selector.clone())
            .h(px(ROW_HEIGHT))
            .flex()
            .items_center()
            .gap_2()
            .px(px(10.))
            .rounded(px(ROW_RADIUS))
            .when(enabled, |row| {
                row.cursor_pointer().hover(|style| style.bg(rgb(SELECTED)))
            })
            .when(!enabled, |row| row.opacity(0.5))
            .child(div().text_color(rgb(DIM)).child(setting.name.clone()))
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .overflow_hidden()
                    .text_right()
                    .child(ellipsis(chosen_name(setting).to_owned())),
            )
            .child(div().text_color(rgb(DIM)).child("›"))
            .on_hint_mouse_down(cx.listener(move |view, _, window, cx| {
                if enabled {
                    view.setting_open = Some(menu);
                }
                window.focus(&view.input.focus_handle(cx));
                window.prevent_default();
                cx.stop_propagation();
                cx.notify();
            }))
            .into_any_element()
    }

    /// The list under the pill, holding `rows`, which a click anywhere
    /// else closes.
    fn render_list(rows: Vec<AnyElement>, cx: &mut Context<Self>) -> gpui::Stateful<gpui::Div> {
        crate::ui::menu::menu()
            .id("setting-choices")
            .debug_selector(|| "setting-choices".to_owned())
            .w(px(CHOICES_WIDTH))
            .max_h(px(CHOICES_HEIGHT))
            .overflow_y_scroll()
            .on_mouse_down_out(cx.listener(|view, event: &MouseDownEvent, _, cx| {
                view.setting_open = None;
                view.setting_closed_at = Some(event.position);
                cx.notify();
            }))
            .children(rows)
    }

    /// The list of what `setting` can be set to, after a line back to
    /// the rows, which says at its right what choosing does to the
    /// conversation.
    fn render_choices(
        menu: Menu,
        setting: &Setting,
        cx: &mut Context<Self>,
    ) -> gpui::Stateful<gpui::Div> {
        let back = div()
            .id("settings-back")
            .debug_selector(|| "settings-back".to_owned())
            .h(px(ROW_HEIGHT))
            .flex()
            .items_center()
            .gap_2()
            .px(px(10.))
            .rounded(px(ROW_RADIUS))
            .text_color(rgb(DIM))
            .cursor_pointer()
            .hover(|style| style.bg(rgb(SELECTED)))
            .child("‹")
            .child(setting.name.clone())
            .child(div().flex_1())
            .children(menu.switch().map(|switch| {
                div()
                    .debug_selector(|| "settings-switch".to_owned())
                    .flex_shrink_0()
                    .text_size(px(12.))
                    .text_color(rgb(FAINT))
                    .child(switch)
            }))
            .on_hint_mouse_down(cx.listener(|view, _, window, cx| {
                view.setting_open = Some(Menu::Rows);
                window.focus(&view.input.focus_handle(cx));
                window.prevent_default();
                cx.stop_propagation();
                cx.notify();
            }));
        let mut list = Self::render_list(vec![back.into_any_element()], cx);
        let mut group = None;
        for (index, choice) in setting.choices.iter().enumerate() {
            if choice.group.is_some() && choice.group != group {
                group.clone_from(&choice.group);
                list = list.child(
                    div()
                        .px(px(10.))
                        .pt_2()
                        .pb_1()
                        .text_size(px(12.))
                        .text_color(rgb(FAINT))
                        .children(group.clone()),
                );
            }
            let chosen = choice.id == setting.value;
            let (id, value) = (setting.id.clone(), choice.id.clone());
            list = list.child(
                div()
                    .id(ElementId::NamedInteger("choice".into(), index as u64))
                    .debug_selector(move || format!("choice-{index}"))
                    .min_h(px(ROW_HEIGHT))
                    .flex()
                    .items_center()
                    .gap_2()
                    .px(px(10.))
                    .py(px(5.))
                    .rounded(px(ROW_RADIUS))
                    .cursor_pointer()
                    .hover(|style| style.bg(rgb(SELECTED)))
                    .child(
                        div()
                            .w(px(10.))
                            .flex_shrink_0()
                            .when(chosen, |mark| mark.child("✓")),
                    )
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .flex()
                            .flex_col()
                            .child(choice.name.clone())
                            .children(choice.description.clone().map(|description| {
                                div()
                                    .text_size(px(12.))
                                    .text_color(rgb(FAINT))
                                    .child(description)
                            })),
                    )
                    .on_hint_click(cx.listener(move |view, _, window, cx| {
                        match menu {
                            Menu::Agent => view.choose_agent(&value, cx),
                            Menu::Setting(_) => view.set(&id, &value, cx),
                            Menu::Rows => {}
                        }
                        window.focus(&view.input.focus_handle(cx));
                    })),
            );
        }
        list
    }
}

/// What each of `settings` is set to, after a dot from the second on, on
/// a line as tall as the text, unless there are none. The values wrap to
/// a second line, which the line hides, when they do not fit, so that it
/// shows as many as fit, each whole.
fn summary(settings: &[Setting]) -> Option<gpui::Div> {
    if settings.is_empty() {
        return None;
    }
    let values = settings.iter().enumerate().map(|(index, setting)| {
        let name = chosen_name(setting);
        div().whitespace_nowrap().child(if index == 0 {
            name.to_owned()
        } else {
            format!("· {name}")
        })
    });
    Some(
        div()
            .min_w_0()
            .h(px(SUMMARY_HEIGHT))
            .line_height(px(SUMMARY_HEIGHT))
            .flex()
            .flex_wrap()
            .gap_x(px(4.))
            .overflow_hidden()
            .text_color(rgb(DIM))
            .children(values),
    )
}

/// The name of what `setting` is set to.
fn chosen_name(setting: &Setting) -> &str {
    setting
        .chosen()
        .map_or(setting.value.as_str(), |choice| choice.name.as_str())
}

/// What the chat's agent spent, in short: the cost, once the agent told
/// one, and how full the context is, as `$0.42 · 61% context`.
fn shown_spent(spent: &Spent) -> Option<String> {
    let cost = (spent.cost() > Microdollars::default()).then(|| spent.cost().to_string());
    let context = spent
        .context
        .map(|context| format!("{}% context", context.percent()));
    let shown: Vec<String> = cost.into_iter().chain(context).collect();
    (!shown.is_empty()).then(|| shown.join(" · "))
}

/// What the chat's agent spent, in words, for the human who asks: the
/// cost, the context, and the tokens of the turns.
fn spent_said(spent: &Spent) -> String {
    let mut said = format!("{} spent so far", spent.cost());
    if let Some(context) = spent.context {
        write!(
            said,
            "\nContext: {} of {} tokens",
            thousands(context.used),
            thousands(context.size)
        )
        .unwrap();
    }
    let tokens = spent.tokens;
    if tokens.total() > 0 {
        write!(
            said,
            "\nTurns: {} tokens in, {} out, {} read from the cache, {} written to it",
            thousands(tokens.input),
            thousands(tokens.output),
            thousands(tokens.cache_read),
            thousands(tokens.cache_write)
        )
        .unwrap();
    }
    said
}

/// `number` with its thousands set apart, as `1,000,000`.
fn thousands(number: u64) -> String {
    let digits = number.to_string();
    let mut said = String::new();
    for (at, digit) in digits.chars().enumerate() {
        if at > 0 && (digits.len() - at).is_multiple_of(3) {
            said.push(',');
        }
        said.push(digit);
    }
    said
}

/// What the choice of an agent says of its program: that Cox downloads
/// it, as that takes a while the first time, or where it runs it from,
/// when it is one the human installed.
fn program_said(program: Program) -> Option<String> {
    match program {
        Program::Named => None,
        Program::Downloaded(download) => Some(format!("Downloads {}", download.version)),
        Program::Installed(path) => Some(format!("Installed: {}", path.display())),
    }
}

#[cfg(test)]
mod program_tests {
    use coxd::agents::{Download, Program};

    use super::program_said;

    #[test]
    fn an_agents_choice_says_where_its_program_is_installed_or_that_cox_downloads_it() {
        assert_eq!(
            program_said(Program::Installed("/opt/homebrew/bin/gemini".into())).as_deref(),
            Some("Installed: /opt/homebrew/bin/gemini")
        );
        let download = Download {
            version: "1.2.3".to_owned(),
            archive: "https://example.com/opencode.zip".to_owned(),
            sha256: "ab12".to_owned(),
        };
        assert_eq!(
            program_said(Program::Downloaded(download)).as_deref(),
            Some("Downloads 1.2.3")
        );
        assert_eq!(program_said(Program::Named), None);
    }
}

#[cfg(test)]
mod spent_tests {
    use coxd::chat::spent::{Context, Spent};

    use super::{shown_spent, spent_said};

    #[test]
    fn the_cost_shows_once_the_agent_told_one() {
        let context = Some(Context {
            used: 30_000,
            size: 1_000_000,
        });
        let before = Spent {
            context,
            ..Spent::default()
        };
        assert_eq!(shown_spent(&before).as_deref(), Some("3% context"));
        let after = Spent {
            session: cox_acp::Microdollars(420_000),
            context,
            ..Spent::default()
        };
        assert_eq!(shown_spent(&after).as_deref(), Some("$0.42 · 3% context"));
        assert_eq!(shown_spent(&Spent::default()), None);
    }

    #[test]
    fn what_the_agent_spent_is_said_with_its_context_and_tokens() {
        let spent = Spent {
            session: cox_acp::Microdollars(206_010),
            context: Some(Context {
                used: 25_162,
                size: 1_000_000,
            }),
            tokens: cox_acp::Tokens {
                input: 6,
                output: 9,
                cache_read: 47_634,
                cache_write: 24_509,
            },
            ..Spent::default()
        };
        assert_eq!(
            spent_said(&spent),
            "$0.21 spent so far\nContext: 25,162 of 1,000,000 tokens\nTurns: 6 tokens in, 9 out, \
             47,634 read from the cache, 24,509 written to it"
        );
    }
}
