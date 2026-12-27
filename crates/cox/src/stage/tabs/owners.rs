//! Whose each tab of the stage is: the project's, as every page the human
//! opens is, or a chat's, as every tab its agent opens is, and the files
//! and terminals the human opens while it is shown (see
//! [`super::groups`]). Every chat's agent sees every page, and judges
//! which are of its work; but a page another chat's agent is at work on,
//! as one it opened or last worked on while that chat takes a turn, it
//! reads and does not act on (see [`Stage::relock`]). The human hands a
//! tab of the project's to the chat shown, and takes a chat's tab back,
//! from the menu of the right button on the tab, which also shows the
//! chat another chat's tab is of. A chat done, marked so or archived, has
//! no tab: its tabs close with it.

use std::collections::{HashMap, HashSet};
use std::rc::Rc;

use gpui::{
    App, Context, EventEmitter, Pixels, Point, SharedString, Window, anchored, deferred,
    prelude::*, px,
};

use super::super::Stage;
use super::groups;
use super::groups::Used;
use super::tab::{Tab, TabContent};
use crate::vim::hints::Hinted as _;

/// What names the chats the stage's tabs are of, by their keys, as the
/// list of chats names them.
pub type Names = Rc<dyn Fn(u64, &App) -> Option<SharedString>>;

/// The human asks to show the chat whose key it holds, of a tab of it.
pub struct ShowChat(pub u64);

impl EventEmitter<ShowChat> for Stage {}

impl Stage {
    /// Names the chats of the tabs, from now on, with `names`.
    pub fn set_names(&mut self, names: Names) {
        self.names = Some(names);
    }

    /// From now on, `wrote` tells the tree of the project's files which
    /// files the chats' agents wrote, for it to mark them in their colors.
    pub fn set_wrote(&mut self, wrote: super::super::files::tree::Wrote, cx: &mut Context<Self>) {
        self.files.update(cx, |tree, _| tree.set_wrote(wrote));
    }

    /// The chats whose agents are at work, taking a turn, are those of
    /// `working` from now on.
    pub fn set_working(&mut self, working: HashSet<u64>, cx: &mut Context<Self>) {
        if self.working != working {
            self.working = working;
            self.relock(cx);
            self.leave_mac_windows(cx);
            cx.notify();
        }
    }

    /// Lets the Mac windows the agents acted in go, of the agents whose
    /// turns ended.
    fn leave_mac_windows(&self, cx: &mut Context<Self>) {
        for tab in &self.tabs {
            if let TabContent::MacWindow(tab) = &tab.content
                && tab
                    .read(cx)
                    .agent()
                    .is_some_and(|chat| !self.working.contains(&chat))
            {
                tab.update(cx, |tab, _| tab.leave());
            }
        }
    }

    /// The agent of the chat acting worked on the page `page`: while that
    /// chat takes a turn, the other agents do not act on it.
    pub(in crate::stage) fn worked_on(&mut self, page: &str, cx: &App) {
        if let Some(chat) = self.owner()
            && self.worked_on.get(page) != Some(&chat)
        {
            self.worked_on.insert(page.to_owned(), chat);
            self.relock(cx);
        }
    }

    /// The chat whose agent is at work on `tab`, if one is, while that
    /// chat takes a turn (see [`groups::user_of`]).
    pub(in crate::stage) fn at_work_on(&self, tab: &Tab) -> Option<u64> {
        let used = match &tab.content {
            TabContent::Page { target, .. } => {
                let page = target.borrow().clone();
                Used::Page(page.and_then(|page| self.worked_on.get(&page).copied()))
            }
            _ => Used::Other(tab.opened_by),
        };
        let chat = groups::user_of(used, tab.owner)?;
        self.working.contains(&chat).then_some(chat)
    }

    /// Tells each chat's relay of the pages another chat's agent is at
    /// work on: the pages of the chats that take a turn, those their
    /// agents last worked on, or else opened, or the human handed them.
    pub(in crate::stage) fn relock(&self, cx: &App) {
        for (&chat, relayed) in &self.relays {
            let locked = self
                .tabs
                .iter()
                .filter_map(|tab| {
                    let TabContent::Page { target, .. } = &tab.content else {
                        return None;
                    };
                    let page = target.borrow().clone()?;
                    let user = self.at_work_on(tab)?;
                    (user != chat).then(|| (page, self.name_of(user, cx).to_string()))
                })
                .collect::<HashMap<_, _>>();
            relayed.pages.lock(locked);
        }
    }

    /// The name of the chat `chat`, or else a name that says which.
    pub(in crate::stage) fn name_of(&self, chat: u64, cx: &App) -> SharedString {
        self.names
            .as_ref()
            .and_then(|names| names(chat, cx))
            .unwrap_or_else(|| "this chat".into())
    }

    /// Hands the tab at `index`, the project's, to the chat `chat`: from
    /// now on, it is that chat's, as those its agent opened are.
    pub(super) fn hand(&mut self, index: usize, chat: u64, cx: &mut Context<Self>) {
        let Some(tab) = self.tabs.iter_mut().nth(index) else {
            return;
        };
        if tab.owner.is_some() || self.done.contains(&chat) {
            return;
        }
        tab.owner = Some(chat);
        if let TabContent::Page { target, .. } = &tab.content
            && let Some(page) = target.borrow().clone()
        {
            self.worked_on.insert(page, chat);
        }
        self.changed(cx);
    }

    /// Takes the tab at `index` back from the chat it is of: from now on,
    /// it is the project's, and no agent is at work on it.
    pub(super) fn take_back(&mut self, index: usize, cx: &mut Context<Self>) {
        let Some(tab) = self.tabs.iter_mut().nth(index) else {
            return;
        };
        if tab.owner.take().is_none() {
            return;
        }
        if let TabContent::Page { target, .. } = &tab.content
            && let Some(page) = target.borrow().clone()
        {
            self.worked_on.remove(&page);
        }
        self.changed(cx);
    }

    /// The chats done, marked so or archived, are those of `done` from
    /// now on. A chat done has no tab on the stage: its tabs close, but
    /// the last of them when the stage has no other, which is the
    /// project's from now on (see [`groups::released`]), and what the
    /// human opens while it is shown is the project's. A chat opened
    /// again starts with no tab.
    pub fn set_done(&mut self, done: HashSet<u64>, window: &mut Window, cx: &mut Context<Self>) {
        self.done = done;
        let owners: Vec<Option<u64>> = self.tabs.iter().map(|tab| tab.owner).collect();
        let groups::Released { closes, stays } = groups::released(&owners, &self.done);
        if let Some(index) = stays {
            self.take_back(index, cx);
        }
        if closes.is_empty() {
            return;
        }
        let had_focus = self.has_focus(window, cx);
        self.tab_menu = None;
        for index in closes.into_iter().rev() {
            self.tabs.remove(index);
        }
        if had_focus {
            self.focus_shown(window, cx);
        }
        self.changed(cx);
    }

    /// Opens the menu of the right button on the tab at `index`, `at`
    /// where the mouse went down.
    pub(in crate::stage) fn open_tab_menu(
        &mut self,
        index: usize,
        at: Point<Pixels>,
        cx: &mut Context<Self>,
    ) {
        self.tab_menu = Some((at, index));
        cx.notify();
    }

    fn close_tab_menu(&mut self, cx: &mut Context<Self>) {
        self.tab_menu = None;
        cx.notify();
    }

    /// The menu of the right button on a tab, if it is open: the human's
    /// tab is handed to the chat shown, a chat's taken back, and another
    /// chat's shows that chat; and any tab but the last closes.
    pub(in crate::stage) fn render_tab_menu(
        &self,
        cx: &mut Context<Self>,
    ) -> Option<impl IntoElement + use<>> {
        let (at, index) = self.tab_menu?;
        let tab = self.tabs.get(index)?;
        let item =
            |id: &'static str, label: SharedString| crate::ui::controls::menu::item(id, label, "");
        let hand_to = tab
            .owner
            .is_none()
            .then_some(self.showing)
            .flatten()
            .filter(|chat| !self.done.contains(chat))
            .map(|chat| (chat, self.name_of(chat, cx)));
        let of_other = tab
            .owner
            .filter(|&owner| Some(owner) != self.showing)
            .map(|chat| (chat, self.name_of(chat, cx)));
        let taken = tab.owner.is_some();
        let closes = self.tabs.len() > 1;
        let menu =
            crate::ui::controls::menu::menu()
                .min_w(px(160.))
                .text_size(px(13.))
                .on_mouse_down_out(cx.listener(|stage, _, _, cx| stage.close_tab_menu(cx)))
                .children(hand_to.map(|(chat, name)| {
                    item("hand-tab", format!("Hand to {name}").into()).on_hint_click(cx.listener(
                        move |stage, _, _, cx| {
                            stage.close_tab_menu(cx);
                            stage.hand(index, chat, cx);
                        },
                    ))
                }))
                .when(taken, |menu| {
                    menu.child(item("take-tab-back", "Take back".into()).on_hint_click(
                        cx.listener(move |stage, _, _, cx| {
                            stage.close_tab_menu(cx);
                            stage.take_back(index, cx);
                        }),
                    ))
                })
                .children(of_other.map(|(chat, name)| {
                    item("show-tab-chat", format!("Show {name}").into()).on_hint_click(cx.listener(
                        move |stage, _, _, cx| {
                            stage.close_tab_menu(cx);
                            cx.emit(ShowChat(chat));
                        },
                    ))
                }))
                .when(closes, |menu| {
                    menu.child(
                        item("close-tab", "Close tab".into()).on_hint_click(cx.listener(
                            move |stage, _, window, cx| {
                                stage.close_tab_menu(cx);
                                let _ = stage.close_tab(index, window, cx);
                            },
                        )),
                    )
                });
        Some(deferred(anchored().position(at).child(menu)).with_priority(2))
    }
}
