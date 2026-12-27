//! Chats marked done: the human marks one from its menu, and Cox marks
//! one whose work came to its end, as a subagent whose report reached the
//! agent that opened it. A chat marked done
//! stays in the list, folded away at its end; it is not unread, nor
//! counted among what waits for the human, and its agent closes, its
//! turn stopped first if one runs; what it had served to the phone is
//! served no more (see [`super::serving`]). A line sent to it reopens it, and
//! starts its agent again, going on with its session. Its report asked
//! again does not, as nothing is sent to it, nor does CI that ends on a
//! pull request it opened: its project holds that (see
//! [`super::pulls`]).
//!
//! Cox does not mark done by itself a chat that has something for the
//! human to look at (see [`Shows`]): marked done, its tabs on the stage
//! close and what it serves stops, before the human saw them.

use std::rc::Rc;
use std::time::Instant;

use cox_core::store::{ChatId, Resolved, ResolvedBy};

use super::{Daemon, NO_STAGE, Slot, State, at_work, working};
use crate::agent::mcp::{PageSaid, ToolRequest};
use crate::chat::conversation::Conversation;

/// How a chat's turn bears on whether it is done, as its conversation
/// stands now.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Turned {
    /// Its agent went back to work by itself, while it was done: it stood
    /// as `was` as the daemon last looked, and stands as `now`.
    Back { was: State, now: State },
}

impl Turned {
    /// How the turn of the chat of `slot`, whose `conversation` stands as
    /// it does now, bears on whether it is done, if it does.
    pub(super) fn of(slot: &Slot, conversation: &Conversation) -> Option<Self> {
        let state = conversation.state();
        match slot.resolved {
            Some(_) if !at_work(slot.state) && at_work(state) => Some(Self::Back {
                was: slot.state,
                now: state,
            }),
            _ => None,
        }
    }
}

/// What a chat an agent opened has for the human to look at, for which
/// Cox does not mark it done by itself once its report is heard: the
/// human marks it done, or the agent that opened it does with
/// `resolve_chat`, once the human has seen it. What its agent opens on
/// the stage to work on, as a page it drives to check its work, is not
/// for the human, and holds nothing open.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(super) struct Shows {
    /// A page its agent showed the human on the stage, with `show_page`,
    /// since the chat was last marked done.
    page: bool,
    /// A page it serves to the human's phone, with `serve_page`.
    served: bool,
    /// A chat its agent opened has something, which marking this one
    /// done would take away with it.
    below: bool,
}

impl Shows {
    /// Whether there is anything.
    pub(super) const fn any(self) -> bool {
        self.page || self.served || self.below
    }

    /// What the agent that opened the chat kept as `number` is told of
    /// why the chat stays open, and how it is marked done, if it has
    /// anything.
    pub(super) fn stays(self, number: i64) -> Option<String> {
        let mut has = Vec::new();
        if self.page {
            has.push("the page it showed the human on the stage");
        }
        if self.served {
            has.push("what it serves to the human's phone");
        }
        if self.below {
            has.push("what a subagent it opened has for the human");
        }
        if has.is_empty() {
            return None;
        }
        Some(format!(
            "Its chat stays open, with {}, for the human to look at: Cox does not mark it done \
             by itself. Once the human has seen it, mark it done with resolve_chat, giving \
             {number}, which closes its tabs on the stage and stops what it serves.",
            has.join(" and ")
        ))
    }
}

/// Why a chat marked done is reopened, as Cox's log says it, so that a
/// chat found open again can be followed back to what opened it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Reopens {
    /// The human reopened it from its menu.
    Human,
    /// The human sent a line in it.
    Submitted,
    /// The human sent a line in it, and it runs on another machine.
    SubmittedAway,
    /// A line its home sent arrives in it, as it runs here for another
    /// machine.
    HomeLine,
    /// The agent that opened it sent it a line, with `agent_continue`.
    Continued,
    /// The standing thread passed word to it.
    Word,
    /// The reports of the chats its agent opened reach it.
    Reports,
    /// CI ended on a pull request it opened, which its agent is told.
    CiEnded,
    /// It was cut off as coxd went, and goes on.
    Resumed,
    /// Its agent is asked to keep what it learned in the wiki.
    WikiSave,
    /// Its agent went back to work by itself (see [`Turned::Back`]).
    TurnedBack { was: State, now: State },
}

impl Reopens {
    /// How the log names it, as its `cause`.
    pub(super) const fn word(self) -> &'static str {
        match self {
            Self::Human => "human",
            Self::Submitted => "submitted",
            Self::SubmittedAway => "submitted_away",
            Self::HomeLine => "home_line",
            Self::Continued => "continued",
            Self::Word => "word",
            Self::Reports => "reports",
            Self::CiEnded => "ci_ended",
            Self::Resumed => "resumed",
            Self::WikiSave => "wiki_save",
            Self::TurnedBack { .. } => "turned_back",
        }
    }

    /// How the chat stood and stands, when it is reopened for that alone.
    const fn states(self) -> Option<(State, State)> {
        match self {
            Self::TurnedBack { was, now } => Some((was, now)),
            _ => None,
        }
    }
}

/// Who marked a chat done, as the log names them.
const fn by_word(by: ResolvedBy) -> &'static str {
    match by {
        ResolvedBy::Human => "human",
        ResolvedBy::Agent => "agent",
    }
}

impl Daemon {
    /// What the chat of `slot` has for the human to look at now.
    pub(super) fn shows(&self, slot: &Slot) -> Shows {
        let served = self
            .mocks()
            .is_some_and(|mocks| !mocks.served.of(slot.key).is_empty());
        let below = self.chats.iter().chain(&self.archived).any(|child| {
            child.parent == Some(slot.key) && child.resolved.is_none() && self.shows(child).any()
        });
        Shows {
            page: slot.shows,
            served,
            below,
        }
    }

    /// Shows the human `page` on the stage of the chat `key`, as its
    /// agent asked, a file at the address Cox hosts it at (see
    /// [`crate::hosting`]), and keeps that the chat shows it, so that it
    /// stays for them (see [`Shows`]). Answers the address shown.
    ///
    /// # Errors
    ///
    /// When no window is there to show it on, or `page` is a file Cox
    /// does not host.
    pub(super) fn show_page(&mut self, key: u64, page: PageSaid) -> Result<String, String> {
        if self.window.is_none() {
            return Err(NO_STAGE.to_owned());
        }
        let url = match page {
            PageSaid::Address(url) => url,
            PageSaid::File { path, after } => self.hosting.address(&path, &after)?,
        };
        let store = Rc::clone(&self.store);
        let slot = self.slot_mut(key).ok_or("the chat has closed")?;
        if !std::mem::replace(&mut slot.shows, true)
            && let Some(kept) = slot.kept
            && let Err(error) = store.keep_shows_page(kept)
        {
            tracing::error!("that the chat shows the human a page is not kept: {error:#}");
        }
        self.ask_stage(key, ToolRequest::ShowPage { url: url.clone() });
        Ok(url)
    }

    /// Marks the chat `key` done, by `by`, unless it is: its agent stops,
    /// and closes once its turn is not running (see
    /// [`Self::rest_resolved`]). The chats its agent opened that are
    /// neither at work nor asking the human are marked done with it. The
    /// standing thread, which is no piece of work, is never marked done,
    /// whoever asks, as a phone's page could.
    pub(super) fn resolve(&mut self, key: u64, by: ResolvedBy) {
        if self.standing_is(key) {
            return;
        }
        let store = Rc::clone(&self.store);
        let Some(slot) = self.slot_mut(key) else {
            return;
        };
        if slot.resolved.is_some() {
            return;
        }
        let resolved = Resolved::now(by);
        slot.resolved = Some(resolved);
        // Its tabs close with it, and the store forgets the page with it.
        slot.shows = false;
        tracing::info!(
            chat = slot.kept.map(ChatId::number),
            key,
            name = %slot.name,
            by = by_word(by),
            state = ?slot.state,
            "a chat is marked done"
        );
        slot.unread = false;
        slot.pulls.seen();
        // Its agent no longer hears of CI that ended in a line of its own.
        if slot.whose.waits() {
            slot.pulls.told.clear();
        }
        if let Some(kept) = slot.kept
            && let Err(error) = store.resolve_chat(kept, Some(resolved))
        {
            tracing::error!("that the chat is done is not kept: {error:#}");
        }
        if let Some(chat) = &mut slot.chat {
            if working(chat.conversation().state()) {
                chat.stop();
            } else {
                chat.rest();
            }
        }
        self.close_away(key);
        self.end_servings(key);
        self.subagent_done(key, by);
        let now = Instant::now();
        let children: Vec<u64> = self
            .chats
            .iter()
            .chain(&self.archived)
            .filter(|child| {
                child.parent == Some(key)
                    && child.resolved.is_none()
                    && !child.at_work(now)
                    && child.state != State::Asking
            })
            .map(|child| child.key)
            .collect();
        for child in children {
            self.resolve(child, by);
        }
        // The worktrees made for it may go now.
        self.tidy_worktrees(Instant::now(), true);
    }

    /// Marks the chat kept as `number`, of the project of the chat `key`,
    /// done, as its agent asked, the way the human's Resolve does (see
    /// [`Self::resolve`]), and answers what was marked, or why it cannot
    /// be: not the chat `key` itself, nor one at work or asking the
    /// human. One done already stays so.
    pub(super) fn resolve_chat(&mut self, key: u64, number: i64) -> Result<String, String> {
        let now = Instant::now();
        let slot = self
            .seen_by(key)
            .ok_or("the chat has closed")?
            .find(|slot| slot.kept.is_some_and(|kept| kept.number() == number))
            .ok_or_else(|| self.no_chat(key, number))?;
        let (target, name) = (slot.key, slot.name.clone());
        let chat = format!("The chat \"{name}\" (chat {number})");
        if target == key {
            return Err(format!(
                "{chat} is this chat: the human marks it done, or Cox does once its work ends."
            ));
        }
        if slot.resolved.is_some() {
            return Ok(format!("{chat} is marked done already."));
        }
        if slot.state == State::Asking {
            return Err(format!(
                "{chat} waits for the human to answer it, so it is not marked done."
            ));
        }
        if slot.at_work(now) {
            return Err(format!(
                "{chat} is at work, so it is not marked done. Mark it once its work ends."
            ));
        }
        let open: Vec<u64> = self
            .seen_by(key)
            .into_iter()
            .flatten()
            .filter(|slot| slot.resolved.is_none() && slot.key != target)
            .map(|slot| slot.key)
            .collect();
        self.resolve(target, ResolvedBy::Agent);
        let with: Vec<String> = open
            .into_iter()
            .filter_map(|key| self.slot(key))
            .filter(|slot| slot.resolved.is_some())
            .filter_map(|slot| slot.kept)
            .map(|kept| format!("chat {}", kept.number()))
            .collect();
        let mut done = format!("Marked the chat \"{name}\" (chat {number}) done");
        if !with.is_empty() {
            done.push_str(", with the chats it opened: ");
            done.push_str(&with.join(", "));
        }
        done.push_str(". Anything that arrives in it reopens it.");
        Ok(done)
    }

    /// Reopens the chat `key`, if it was marked done, for `why`, which the
    /// log keeps; answers whether it was.
    pub(super) fn reopen(&mut self, key: u64, why: Reopens) -> bool {
        let store = Rc::clone(&self.store);
        let Some(slot) = self.slot_mut(key) else {
            return false;
        };
        let Some(resolved) = slot.resolved.take() else {
            return false;
        };
        let states = why.states();
        tracing::info!(
            chat = slot.kept.map(ChatId::number),
            key,
            name = %slot.name,
            cause = why.word(),
            by = by_word(resolved.by),
            done_at = %marked_at(resolved),
            was = states.map(|(was, _)| tracing::field::debug(was)),
            now = states.map(|(_, now)| tracing::field::debug(now)),
            "a chat marked done is reopened"
        );
        if let Some(kept) = slot.kept
            && let Err(error) = store.resolve_chat(kept, None)
        {
            tracing::error!("that the chat is reopened is not kept: {error:#}");
        }
        true
    }

    /// Says in the log that the chat `key`, reopened for `why` to take a
    /// line, did not take it: it is open with no turn of that line.
    pub(super) fn reopened_untold(&self, key: u64, why: Reopens) {
        let slot = self.slot(key);
        tracing::warn!(
            chat = slot.and_then(|slot| slot.kept).map(ChatId::number),
            key,
            name = slot.map(|slot| slot.name.as_str()),
            cause = why.word(),
            "a chat reopened for a line did not take it"
        );
    }

    /// Reopens each chat of `turns` whose agent went back to work by
    /// itself, and closes the agents of those done whose turn stopped
    /// since (see [`Self::rest_resolved`]).
    pub(super) fn turned(&mut self, turns: Vec<(u64, Turned)>) {
        self.rest_resolved();
        for (key, turned) in turns {
            match turned {
                Turned::Back { was, now } => {
                    self.reopen(key, Reopens::TurnedBack { was, now });
                }
            }
        }
    }

    /// Closes the agent of each chat marked done whose turn is not
    /// running: one stopped as it was marked closes once it stopped.
    pub(super) fn rest_resolved(&mut self) {
        for slot in self.chats.iter_mut().chain(&mut self.archived) {
            if slot.resolved.is_none() {
                continue;
            }
            if let Some(chat) = &mut slot.chat
                && chat.is_open()
                && !working(chat.conversation().state())
            {
                chat.rest();
            }
        }
    }
}

/// When `resolved` was marked, as the log says it: the time, or the
/// milliseconds kept, when they are no time.
fn marked_at(resolved: Resolved) -> String {
    jiff::Timestamp::from_millisecond(resolved.at)
        .map_or_else(|_| resolved.at.to_string(), |at| at.to_string())
}
