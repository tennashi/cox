//! Start at login on the settings screen: whether coxd starts as the
//! human logs in, which is off until they turn it on here, having read
//! what that writes (see [`crate::login_item`]). The section asks launchd
//! how the launch agent stands, apart from the window's thread, and says
//! it as it is: turned off in System Settings, or ended by launchd for
//! Cox's code signature.

use gpui::{Context, Window, div, prelude::*};

use super::chip;
use super::words::Words;
use crate::login_item::{self, State};
use crate::vim::hints::Hinted as _;
use coxd::theme::{ACCENT, ASKING, FAILED, FAINT};

/// Whether coxd starts at login, to change.
pub struct LoginSection {
    /// How the launch agent stands, once launchd answered.
    state: Option<State>,
    /// Why the choice could not be made, if it could not.
    failed: Option<String>,
    words: Words,
}

impl LoginSection {
    /// The section, asking launchd how the launch agent stands, writing
    /// what it says in `words`.
    pub fn new(words: Words, cx: &mut Context<Self>) -> Self {
        Self::ask(None, cx);
        Self {
            state: None,
            failed: None,
            words,
        }
    }

    /// Turns the launch agent `on` or off first, if asked, then asks
    /// launchd how it stands, apart from the window's thread.
    fn ask(on: Option<bool>, cx: &mut Context<Self>) {
        cx.spawn(async move |this, cx| {
            let (turned, state) = cx
                .background_spawn(async move {
                    let turned = match on {
                        Some(true) => login_item::turn_on(),
                        Some(false) => login_item::turn_off(),
                        None => Ok(()),
                    };
                    (turned, login_item::state())
                })
                .await;
            this.update(cx, |section, cx| {
                section.failed = turned.err().map(|error| {
                    tracing::error!("coxd's start at login is not changed: {error:#}");
                    format!("Cox cannot change it: {error:#}")
                });
                section.state = Some(state);
                cx.notify();
            })
            .ok();
        })
        .detach();
    }

    /// What the section shows, for `cox --inspect state`.
    #[must_use]
    pub fn described(&self) -> String {
        let state = match &self.state {
            None => "asking launchd",
            Some(State::Off) => "off",
            Some(State::On { last_stop: None }) => "on",
            Some(State::On { last_stop: Some(_) }) => {
                "on, and launchd last ended coxd for its code signature"
            }
            Some(State::OffInLoginItems) => "turned off under Login Items",
            Some(State::NotInstalled) => "off, as this Cox is not installed",
        };
        match &self.failed {
            Some(why) => format!("Start at login: {state}; failed — {why}"),
            None => format!("Start at login: {state}"),
        }
    }

    /// What the line under the switch says, and in which color.
    fn told(&self) -> Option<(String, u32)> {
        if let Some(why) = &self.failed {
            return Some((why.clone(), FAILED));
        }
        match self.state.as_ref()? {
            State::Off => None,
            State::On { last_stop: None } => {
                Some(("coxd starts the next time you log in.".to_owned(), ACCENT))
            }
            State::On {
                last_stop: Some(why),
            } => Some((
                format!(
                    "launchd ended coxd at the last login for its code signature ({why}). \
                     That can follow an update, since Cox is signed with a certificate of its \
                     own, not one from Apple. Cox registered this build again as it opened, \
                     and coxd starts when the window opens meanwhile."
                ),
                ASKING,
            )),
            State::OffInLoginItems => Some((
                "Cox is turned off under Login Items in System Settings: turn it on there \
                 for coxd to start at login."
                    .to_owned(),
                ASKING,
            )),
            State::NotInstalled => Some((
                "Only an installed Cox has coxd start at login.".to_owned(),
                FAINT,
            )),
        }
    }
}

impl Render for LoginSection {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let mut words = self.words.part();
        let on = matches!(self.state, Some(State::On { .. } | State::OffInLoginItems));
        let chips =
            [(false, "login-off", "Off"), (true, "login-on", "On")].map(|(choice, id, label)| {
                chip(
                    id.to_owned(),
                    label.to_owned(),
                    self.state.is_some() && on == choice,
                )
                .on_hint_click(cx.listener(move |_, _, _, cx| Self::ask(Some(choice), cx)))
            });
        let section = div()
            .flex()
            .flex_col()
            .gap_2()
            .child(words.heading("START AT LOGIN"))
            .child(words.about(&format!(
                "Have coxd, which runs the chats, start when you log in, so that schedules \
                 run before you open the window. Off until you turn it on. On, Cox writes \
                 ~/Library/LaunchAgents/{}.plist, which starts Cox itself as coxd, and which \
                 macOS lists under Login Items in System Settings. Off, Cox removes the file.",
                login_item::LABEL
            )))
            .child(div().flex().flex_wrap().gap_2().children(chips));
        match self.told() {
            Some((told, color)) => section.child(
                words
                    .note(&told, color)
                    .debug_selector(|| "login-told".to_owned()),
            ),
            None => section,
        }
    }
}
