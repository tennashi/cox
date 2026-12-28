//! The chats a chat's agent opens, its subagents: whose each is
//! ([`Whose`]), and whether the agent that opened it heard what it came to
//! ([`Report`], [`Behind`]).
//!
//! - An agent opens one with `agent` ([`Daemon::ready_here`],
//!   [`Daemon::open_child`]), waits for its report with `agent_report`
//!   ([`Daemon::wait_chat`]), sends it another line with `agent_continue`
//!   ([`Daemon::continue_chat`]) and stops it with `agent_stop`
//!   ([`Daemon::stop_subagent`]).
//! - Cox tells the agent the reports it did not wait for
//!   ([`Daemon::tell_reports`]), and marks a chat done once its report was
//!   heard and nothing of it runs ([`Daemon::rest_heard`]).
//! - The chats of an agent that never hears them become the human's
//!   ([`Daemon::orphan`]).
//!
//! The standing thread's agent opens and continues chats the same way, and
//! passes word to a chat it did not open ([`Daemon::pass_word`]).

use std::path::Path;
use std::rc::Rc;
use std::time::Instant;

use cox_core::entry;
use cox_core::store::{ChatId, Named, ResolvedBy};
use tokio::sync::oneshot;

use super::made::making::{Child, Worktree};
use super::resolve::Reopens;
use super::wire::FromDaemon;
use super::{
    Daemon, NAME_LENGTH, OpenedBy, Slot, State, at_work, measured, peers, standing, working,
};
use crate::agent::mcp::{OpenedChat, Stopped, Subagent, Took, Waited, Went, Within};
use crate::agent::setup::{Setup, Withheld};
use crate::chats::chat::handover::Line;
use crate::chats::workflow;
use crate::programs::agents::Known;
use crate::project::worktrees;

/// What a chat an agent opens on this machine is to be, ready to open once
/// its folder is there (see [`Daemon::ready_here`]).
pub(super) struct Ready {
    /// The project it opens in, by its place in the projects.
    pub project: usize,
    /// How it is set up, but for the folder that is yet to be made.
    pub setup: Setup,
    /// What it is not given of the setup asked for it.
    pub withheld: Withheld,
    /// The agent it talks to, unless that is its opener's.
    pub agent: Option<Known>,
    /// The worktree to make for it, unless it works in a folder that is
    /// there.
    pub worktree: Option<Worktree>,
}

/// Whose a chat is: who reads what it comes to once its turn ends.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Whose {
    /// The human's: a turn that ends waits for them, until they look.
    Human,
    /// The agent's of the chat `parent`, which opened it and hears how it
    /// stands, as `report` says. The human still hears of what it asks
    /// them.
    Agent { parent: u64, report: Report },
}

impl Whose {
    /// Whose a chat opened from the chat `parent`, if one opened it, is:
    /// the agent's that opened it.
    pub(super) fn opened(parent: Option<u64>) -> Self {
        match parent {
            Some(parent) => Self::Agent {
                parent,
                report: Report::Working,
            },
            None => Self::Human,
        }
    }

    /// Whose a chat the chat `parent` opened, if one did, is, as kept:
    /// the agent's that ran it, which heard of it as `report` says, or,
    /// with none kept, the human's alone.
    pub(super) fn kept(parent: Option<u64>, report: Option<Report>) -> Self {
        match (parent, report) {
            (Some(parent), Some(report)) => Self::Agent { parent, report },
            _ => Self::Human,
        }
    }

    /// Whether the agent that opened the chat heard what it came to last,
    /// unless the chat is the human's alone.
    pub(super) fn report(self) -> Option<Report> {
        match self {
            Self::Agent { report, .. } => Some(report),
            Self::Human => None,
        }
    }

    /// Whether a turn that ends waits for the human: the chat is theirs.
    pub(super) fn waits(self) -> bool {
        self == Self::Human
    }

    /// The agent that opened the chat and hears its report, and the
    /// report, unless the chat is the human's alone.
    pub(super) fn reports(&mut self) -> Option<(u64, &mut Report)> {
        match self {
            Self::Agent { parent, report } => Some((*parent, report)),
            Self::Human => None,
        }
    }
}

/// Whether the agent that opened a chat heard what the chat came to last:
/// its report, once it ended its turn, or what it asks the human.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Report {
    /// It is at work, or has not come to anything yet.
    Working,
    /// It came to something the agent has not heard: Cox tells the agent
    /// in the human's place once the agent's own turn is not running
    /// (see [`Daemon::tell_reports`]).
    Pending,
    /// The agent heard it, from Cox or from `agent_report`.
    Heard,
}

impl Report {
    /// How it is kept.
    pub(super) const fn word(self) -> &'static str {
        match self {
            Self::Working => "working",
            Self::Pending => "pending",
            Self::Heard => "heard",
        }
    }

    /// What `word` keeps; one Cox does not know has come to nothing yet.
    pub(super) fn from_word(word: &str) -> Self {
        match word {
            "pending" => Self::Pending,
            "heard" => Self::Heard,
            _ => Self::Working,
        }
    }

    /// The report of a chat that stood as `was` and stands as `now`: one
    /// that goes back to work has none, and one that stops working has
    /// one pending.
    /// What the agent heard of what the chat runs in the background goes
    /// as `behind` does: back at work, it heard nothing of what it runs
    /// now, and once what it heard of ended, and the background
    /// `settled`, it hears so.
    pub(super) fn as_it_goes(
        self,
        was: State,
        now: State,
        behind: Behind,
        settled: bool,
    ) -> (Self, Behind) {
        let report = match (at_work(was), at_work(now)) {
            (_, true) => return (Self::Working, Behind::Untold),
            (true, false) => Self::Pending,
            (false, false) => self,
        };
        if behind == Behind::Told && settled {
            let report = if report == Self::Heard {
                Self::Pending
            } else {
                report
            };
            return (report, Behind::Ended);
        }
        (report, behind)
    }

    /// The report of a chat one of whose pull requests' CI ended: the agent
    /// that heard its last report hears it again, with how CI ended;
    /// otherwise it hears so with the report it has yet to hear.
    pub(super) fn ci_ended(&mut self) {
        if *self == Self::Heard {
            *self = Self::Pending;
        }
    }
}

/// What the agent that opened a chat heard of what the chat's agent runs
/// in the background, apart from its turns: once it heard its report
/// while something ran, it hears again once all of that ended.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Behind {
    /// It heard nothing of it.
    Untold,
    /// Its report said the chat works in the background.
    Told,
    /// What ran in the background ended since: its report says so.
    Ended,
}

/// When the agent of the chat that opened subagents can hear their
/// reports.
pub(super) enum Hears {
    /// Now: it waits for a line, or its closed chat starts again on one.
    Now,
    /// Once its turn ends.
    Later,
    /// Never: its chat is archived, gone, or closed for good, so that the
    /// subagents are the human's.
    Never,
}

/// Why a subagent titled `name` that waits for the human is sent nothing.
fn waits_for_human(name: &str) -> String {
    format!(
        "The subagent \"{name}\" waits for the human to answer: it goes on once they do. Get \
         its report with agent_report, giving its title, then continue it."
    )
}

/// How a chat that works on another machine took a line owed it as `owed`
/// says, being `at_work` there or not.
pub(super) fn took_away(owed: peers::mirrors::Owed, at_work: bool) -> Took {
    match owed {
        peers::mirrors::Owed::Sent if at_work => Took::Away,
        peers::mirrors::Owed::Sent => Took::Started,
        peers::mirrors::Owed::Waits(why) => Took::Owed(why),
    }
}

impl Daemon {
    /// The project a chat the chat `key` opens is of, by its place: its
    /// own, or, for the standing thread, which is in none, the one it
    /// names as `named` (see [`standing::brief::project_named`]); or why it
    /// opens in none. No other chat names one: its subagents work in its
    /// own project, so that each is listed under it.
    fn opens_in(&self, key: u64, named: Option<&str>) -> Result<usize, String> {
        if self.standing_is(key) {
            return standing::brief::project_named(&self.projects, named);
        }
        match named {
            None => Ok(self.slot(key).ok_or("the chat is gone")?.project),
            Some(_) => Err(
                "a subagent works in this chat's project: only the human's standing thread \
                 names another"
                    .to_owned(),
            ),
        }
    }

    /// Sends `reports`, of the chats the agent of the chat `key` opened,
    /// to that agent, as [`Self::go_on`] sends a line. The standing
    /// thread's agent is told after them what any line that starts a turn
    /// of it tells (see [`standing::Standing::projects`]), which the human, who
    /// reads the reports themselves, does not see.
    fn go_on_reports(&mut self, key: u64, mut reports: entry::Reports) -> bool {
        let reopened = self.reopen(key, Reopens::Reports);
        let _ = self.start_again(key);
        let projects = self
            .standing_is(key)
            .then(|| self.standing_projects(key))
            .flatten();
        if let Some(says) = projects
            .as_ref()
            .and_then(|projects| projects.says.as_ref())
        {
            reports.line.push_str("\n\n");
            reports.line.push_str(says);
        }
        let went = self.chat(key).is_some_and(|chat| chat.reported(reports));
        if reopened && !went {
            self.reopened_untold(key, Reopens::Reports);
        }
        if went
            && let Some(projects) = &projects
            && let Some(standing) = &mut self.standing
        {
            standing.told(projects);
            standing.told_what_was_held();
        }
        went
    }

    /// Answers `answer` with how the chat kept as `number`, of the
    /// project of the chat `asking`, stands once it is not at work, nor
    /// holds a line it has yet to take, or at
    /// once when it is not. Asking sends the chat nothing, so one marked
    /// done stays done, as its agent heard its report already.
    pub(super) fn wait_chat(
        &mut self,
        asking: u64,
        number: i64,
        answer: oneshot::Sender<Result<Waited, String>>,
    ) {
        let Some(key) = self.numbered(asking, number) else {
            answer.send(Err(self.no_chat(asking, number))).ok();
            return;
        };
        let Some(chat) = self.chat(key) else {
            answer.send(Ok(Waited::default())).ok();
            return;
        };
        let (state, holds) = (chat.conversation().state(), chat.holds());
        let last = self.slot(key).map_or(state, |slot| slot.state);
        let state = self
            .mirrors
            .get(&key)
            .map_or(state, |mirror| mirror.state(last));
        if at_work(state) || holds {
            self.waiting.retain(|(_, answer)| !answer.is_closed());
            self.waiting.push((key, answer));
            self.wait_away(key);
        } else {
            answer.send(Ok(self.stands(key).unwrap_or_default())).ok();
            self.heard(key);
        }
    }

    /// Sends `text`, in the place of the chat `asking`, to the subagent it
    /// names as `subagent`, one it opened, as its next line: brought back
    /// to the list if archived, and its agent started again on its session
    /// first if it is closed, as one cut off by a stop, or by coxd going,
    /// is. The chat `asking` hears its report once it ends, as it heard
    /// the first, even if the human took the chat meanwhile.
    ///
    /// A subagent at work is not cut off: the line goes into the turn it
    /// takes, when its agent takes lines so, or else is held until it
    /// waits for one (see [`super::chat::Chat::told_at_work`]), and one report comes,
    /// of the turn that took it. One waiting for the human is sent
    /// nothing, as their answer comes first. Answers its number and
    /// title, and how it took the line, or why it cannot go on.
    ///
    /// The standing thread sends a chat it did not open a line too, which
    /// is how it passes word (see [`Self::pass_word`]).
    pub(super) fn continue_chat(
        &mut self,
        asking: u64,
        subagent: &Subagent,
        text: &str,
    ) -> Result<(u64, String, Went), String> {
        if text.trim().is_empty() {
            return Err("no prompt: say what the subagent is to do next as `prompt`".to_owned());
        }
        let standing = self.standing_is(asking);
        let (child, name) = match subagent {
            // The thread names any chat it reads by its number.
            Subagent::Number(number) if standing => self
                .read_by(asking)
                .and_then(|mut read| {
                    read.find(|slot| slot.kept.is_some_and(|kept| kept.number() == *number))
                })
                .map(|slot| (slot.key, slot.name.clone()))
                .ok_or_else(|| format!("No chat {number} is kept, in any project."))?,
            _ => self.find_subagent(asking, subagent).map_err(|why| {
                let why = why.replace("agent_report", "agent_continue");
                if standing {
                    format!("{why} A chat you did not open goes by its number, as `chat`.")
                } else {
                    why
                }
            })?,
        };
        let slot = self.slot(child).ok_or_else(|| format!("no chat {child}"))?;
        if slot.parent != Some(asking) {
            if standing {
                return self.pass_word(asking, child, name, text);
            }
            return Err(format!(
                "The chat \"{name}\" is not a subagent this chat ran with agent: only those go \
                 on with agent_continue."
            ));
        }
        if slot.state == State::Asking {
            return Err(waits_for_human(&name));
        }
        let now = Instant::now();
        let at_work = slot.at_work(now);
        if self.archived.iter().any(|slot| slot.key == child) {
            self.archive(child, false);
            // Back under the chat that opened it, as a subagent opened anew
            // is, without taking the human's eye.
            self.reveals.retain(|key| *key != child);
        }
        self.reopen(child, Reopens::Continued);
        let line = cox_core::peer::Order::Line {
            text: text.to_owned(),
            attached: Vec::new(),
            from: cox_core::peer::Speaker::Parent,
        };
        let took = if let Some(owed) = self.order_away(child, &line) {
            took_away(owed, at_work)
        } else {
            self.start_again(child).map_err(|why| {
                format!(
                    "The subagent \"{name}\" cannot start again: the worktree it works in is \
                     gone, and Cox cannot make it again: {why}."
                )
            })?;
            let chat = self.chat(child).ok_or_else(|| format!("no chat {child}"))?;
            match chat.conversation().state() {
                State::Asking => return Err(waits_for_human(&name)),
                State::Closed => {
                    return Err(format!(
                        "The subagent \"{name}\" is closed and cannot start again, as when the \
                         folder it worked in is gone: run the work anew with agent."
                    ));
                }
                _ => chat.told_at_work(text, now),
            }
        };
        // Whose it is goes back to what it was opened as.
        if let Some(slot) = self.slot_mut(child) {
            slot.whose = Whose::opened(Some(asking));
        }
        Line::Parent.record(&self.telemetry, self.role(child));
        Ok((child, name, Went::Sent(took)))
    }

    /// Sends `text`, from the standing thread, whose chat goes by
    /// `thread`, to the chat `to`, titled `name`, which the thread did not
    /// open, as its next line, marked as the thread's (see
    /// [`standing::word`]): brought back to the list if archived, reopened
    /// if marked done, and its agent started again first if it is closed,
    /// as a line of the human's does; one with no line yet is named after
    /// `text`. The chat stays whose it was: its
    /// report goes where it went, and none comes to the thread, which
    /// reads it. A chat at work takes the line as a subagent does (see
    /// [`Self::continue_chat`]). Answers the chat, its project and how it
    /// took the line, or why the line did not go: a chat waiting for the
    /// human is sent nothing.
    fn pass_word(
        &mut self,
        thread: u64,
        to: u64,
        name: String,
        text: &str,
    ) -> Result<(u64, String, Went), String> {
        let slot = self.slot(to).ok_or_else(|| format!("no chat {to}"))?;
        let project = self.projects[slot.project].name.clone();
        let chat = format!(
            "The chat \"{name}\" (chat {}), of the project \"{project}\",",
            self.number_of(to)?
        );
        let asks = format!(
            "{chat} waits for the human to answer it, so nothing is sent to it: your line did \
             not go. Tell the human so; it takes a line once they answered."
        );
        if slot.state == State::Asking {
            return Err(asks);
        }
        let now = Instant::now();
        let at_work = slot.at_work(now);
        if self.archived.iter().any(|slot| slot.key == to) {
            self.archive(to, false);
        }
        self.reopen(to, Reopens::Word);
        // A chat with no line yet is named after its first: after the
        // word itself, not the mark the line starts with.
        let store = Rc::clone(&self.store);
        let first = text.lines().map(str::trim).find(|line| !line.is_empty());
        let name = self.slot_mut(to).map_or(name, |slot| {
            slot.name_after(None, first, &store);
            slot.name.clone()
        });
        let thread = self.slot(thread).map_or_default(|slot| slot.name.clone());
        let text = standing::word(&thread, text);
        let line = cox_core::peer::Order::Line {
            text: text.clone(),
            attached: Vec::new(),
            from: cox_core::peer::Speaker::Parent,
        };
        if let Some(owed) = self.order_away(to, &line) {
            let took = took_away(owed, at_work);
            return Ok((to, name, Went::Passed { project, took }));
        }
        self.start_again(to).map_err(|why| {
            format!(
                "{chat} cannot start again: the worktree it works in is gone, and Cox cannot \
                 make it again: {why}."
            )
        })?;
        let took = self
            .chat(to)
            .and_then(|to| match to.conversation().state() {
                State::Closed => None,
                State::Asking => Some(Err(asks)),
                _ => Some(Ok(to.told_at_work(&text, now))),
            });
        let Some(took) = took else {
            return Err(format!(
                "{chat} is closed and cannot start again, so your line did not go: tell the \
                 human so."
            ));
        };
        let took = took?;
        Ok((to, name, Went::Passed { project, took }))
    }

    /// Stops, in the place of the chat `asking`, the subagent it names as
    /// `subagent`, one it opened, as the human stops a chat: its turn, as
    /// it waits for the human too, whose question goes; or, once its turn
    /// ended, what its agent runs in the background, by ending the agent,
    /// which the next line starts again on its session. Its chat stays
    /// open, and shows that the agent of `asking` stopped it, for `reason`
    /// if given. Answers its number and title, and what was stopped, or why
    /// it cannot be stopped: one the human took over is theirs.
    pub(super) fn stop_subagent(
        &mut self,
        asking: u64,
        subagent: &Subagent,
        reason: Option<&str>,
    ) -> Result<(u64, String, Stopped), String> {
        let (child, name) = self
            .find_subagent(asking, subagent)
            .map_err(|why| why.replace("agent_report", "agent_stop"))?;
        let slot = self.slot(child).ok_or_else(|| format!("no chat {child}"))?;
        if slot.parent != Some(asking) {
            return Err(format!(
                "The chat \"{name}\" is not a subagent this chat ran with agent: only those are \
                 stopped with agent_stop. Ask the human to stop it."
            ));
        }
        if slot.whose == Whose::Human {
            return Err(format!(
                "The human took the subagent \"{name}\" over, so it is theirs to stop: ask \
                 them to."
            ));
        }
        let background = slot.at_work(Instant::now());
        if self.mirrors.contains_key(&child) {
            if !background {
                return Ok((child, name, Stopped::Nothing));
            }
            let stopped = match self.order_away(child, &cox_core::peer::Order::Stop) {
                Some(peers::mirrors::Owed::Waits(_)) => Stopped::Queued,
                _ => Stopped::Turn,
            };
            return Ok((child, name, stopped));
        }
        let opener = self.slot(asking).map_or_default(|slot| slot.name.clone());
        let Some(chat) = self.chat(child) else {
            return Ok((child, name, Stopped::Nothing));
        };
        let stopped = if working(chat.conversation().state()) {
            Stopped::Turn
        } else if background {
            Stopped::Background
        } else {
            return Ok((child, name, Stopped::Nothing));
        };
        chat.note(
            match reason.map(str::trim).filter(|reason| !reason.is_empty()) {
                Some(reason) => format!("The agent of \"{opener}\" stopped this chat: {reason}"),
                None => format!("The agent of \"{opener}\" stopped this chat."),
            },
        );
        match stopped {
            Stopped::Turn => chat.stop(),
            Stopped::Background | Stopped::Nothing | Stopped::Queued => chat.end_background(),
        }
        Ok((child, name, stopped))
    }

    /// The key of the chat kept as `number`, among those the agent of the
    /// chat `asking` may ask about: the number `agent` answered, the one
    /// `read_chat` and `resolve_chat` take, which stays the chat's when
    /// Cox starts again, as its key does not.
    pub(super) fn numbered(&self, asking: u64, number: i64) -> Option<u64> {
        self.seen_by(asking)?
            .find(|slot| slot.kept.is_some_and(|kept| kept.number() == number))
            .map(|slot| slot.key)
    }

    /// The number the chat `key` is kept by, which its agent's tools name
    /// it by, or why it has none.
    pub(super) fn number_of(&self, key: u64) -> Result<i64, String> {
        self.slot(key)
            .and_then(|slot| slot.kept)
            .map(ChatId::number)
            .ok_or_else(|| "the chat is not kept, so it has no number".to_owned())
    }

    /// The key and the title of the chat the agent of the chat `asking`
    /// names as `subagent`: by the number it is kept by, among the chats
    /// it may see, or by its title, among those it opened; or why there
    /// is none, or, when several have the title, which they are, by
    /// their numbers.
    pub(super) fn find_subagent(
        &self,
        asking: u64,
        subagent: &Subagent,
    ) -> Result<(u64, String), String> {
        let title = match subagent {
            Subagent::Number(number) => {
                return self
                    .numbered(asking, *number)
                    .and_then(|key| self.slot(key))
                    .map(|slot| (slot.key, slot.name.clone()))
                    .ok_or_else(|| self.no_chat(asking, *number));
            }
            Subagent::Title(title) => title,
        };
        let own: Vec<&Slot> = self
            .chats
            .iter()
            .chain(&self.archived)
            .filter(|slot| slot.parent == Some(asking))
            .collect();
        let titled: Vec<&Slot> = own
            .iter()
            .copied()
            .filter(|slot| slot.name == *title)
            .collect();
        match titled[..] {
            [slot] => Ok((slot.key, slot.name.clone())),
            [] if own.is_empty() => Err(format!(
                "No subagent of this chat is titled \"{title}\": this chat opened none."
            )),
            // A subagent's agent may title its chat anew: the human sees
            // it by that title now.
            [] => Err(format!(
                "No subagent of this chat is titled \"{title}\". Its subagents go by {} now: \
                 give agent_report one of those, and name it so to the human.",
                own.iter()
                    .map(|slot| format!("\"{}\"", slot.name))
                    .collect::<Vec<_>>()
                    .join(", ")
            )),
            _ => Err(format!(
                "Several subagents of this chat are titled \"{title}\", with the numbers {}: \
                 give agent_report the number of the one you mean as `chat`.",
                titled
                    .iter()
                    .filter_map(|slot| Some(slot.kept?.number().to_string()))
                    .collect::<Vec<_>>()
                    .join(" and ")
            )),
        }
    }

    /// Marks the report of the chat `key` heard by the agent that opened
    /// it, so that Cox does not tell it again; the chat is done once it
    /// rests (see [`Self::rest_heard`]).
    /// What it heard of what the chat runs in the background, it hears
    /// again once that ended (see [`Behind`]).
    pub(super) fn heard(&mut self, key: u64) {
        let behind = if self
            .chat(key)
            .is_some_and(|chat| !chat.background().is_empty())
        {
            Behind::Told
        } else {
            Behind::Untold
        };
        if let Some(slot) = self.slot_mut(key) {
            if let Some((_, report)) = slot.whose.reports() {
                if *report == Report::Pending {
                    *report = Report::Heard;
                }
                slot.behind = behind;
            }
            if let Whose::Agent { .. } = slot.whose {
                slot.pulls.told.clear();
            }
        }
    }

    /// Marks done each chat an agent opened whose report reached that
    /// agent and nothing of which runs at `now`: the pull requests it opened do not hold it
    /// open, as its project holds them (see [`super::pulls`]). Cox looks each
    /// time it settles, as a report may be heard while its
    /// chat still counts as at work, which only time ends (see
    /// [`super::chat::Chat::goes_on`]). One the human reopens is theirs, and one sent
    /// a line is at work, so neither is marked again. One that has
    /// something for the human to look at stays open for them (see
    /// [`super::resolve::Shows`]).
    pub(super) fn rest_heard(&mut self, now: Instant) {
        let rest: Vec<u64> = self
            .chats
            .iter()
            .chain(&self.archived)
            .filter(|slot| {
                let heard = matches!(
                    slot.whose,
                    Whose::Agent {
                        report: Report::Heard,
                        ..
                    }
                );
                // A line sent since Cox last looked started a turn its
                // slot does not say yet.
                let turn = slot
                    .chat
                    .as_ref()
                    .is_some_and(|chat| working(chat.conversation().state()));
                heard
                    && slot.behind == Behind::Untold
                    && slot.resolved.is_none()
                    && !turn
                    && !slot.at_work(now)
                    && !self.shows(slot).any()
            })
            .map(|slot| slot.key)
            .collect();
        for key in rest {
            self.resolve(key, ResolvedBy::Agent);
        }
    }

    /// Tells the agent of each chat that opened subagents, in the human's
    /// place, the reports it has not heard, in one line once its turn is
    /// not running at `now`, and the standing thread's once the human's
    /// talk with it has settled besides (see [`Self::hears_reports`]), and
    /// gives the human the subagents of a chat whose agent never hears
    /// them. A report is heard once its line went: while
    /// a closed agent does not start again to take it, it stays pending,
    /// for when the chat is open again or Cox next starts. Answers whether
    /// it told any agent.
    pub(super) fn tell_reports(&mut self, now: Instant) -> bool {
        let mut pending: Vec<(u64, Vec<u64>)> = Vec::new();
        for slot in self.chats.iter().chain(&self.archived) {
            if let Whose::Agent {
                parent,
                report: Report::Pending,
            } = slot.whose
            {
                match pending.iter_mut().find(|(of, _)| *of == parent) {
                    Some((_, children)) => children.push(slot.key),
                    None => pending.push((parent, vec![slot.key])),
                }
            }
        }
        let mut told = false;
        for (parent, children) in pending {
            match self.hears_reports(parent, now) {
                Hears::Now => {
                    // A closed agent that did not start again is not tried
                    // on each look, which would tell its chat why each time.
                    let closed = self
                        .chat(parent)
                        .is_some_and(|chat| chat.conversation().state() == State::Closed);
                    if !closed {
                        self.deaf.remove(&parent);
                    } else if self.deaf.contains(&parent) {
                        continue;
                    }
                    let (of, lines): (Vec<entry::Report>, Vec<String>) = children
                        .iter()
                        .filter_map(|&child| {
                            let slot = self.slot(child)?;
                            let (name, ended) = (slot.name.clone(), slot.behind == Behind::Ended);
                            let number = slot.kept?.number();
                            let stands = self.stands(child)?;
                            Some((
                                workflow::subagent_reported(&name, &stands),
                                workflow::subagent_report(number, &name, &stands, ended),
                            ))
                        })
                        .unzip();
                    let line = workflow::SUBAGENT_REPORTS.say(&[("reports", &lines.join("\n\n"))]);
                    if self.go_on_reports(parent, entry::Reports { of, line }) {
                        for child in children {
                            self.heard(child);
                        }
                        told = true;
                    } else {
                        tracing::warn!(
                            chat = parent,
                            "the chat's agent did not take its subagents' reports, which stay \
                             pending"
                        );
                        self.deaf.insert(parent);
                    }
                }
                Hears::Later => {}
                Hears::Never => self.orphan(parent),
            }
        }
        told
    }

    /// When Cox tells the agent of the chat `key` the reports of the
    /// subagents it opened, by itself, at `now`: when it can hear them
    /// (see [`Self::hears`]), and, the standing thread's, later while the
    /// human talks with it (see [`standing::Talk`]). The reports stay
    /// pending meanwhile, which is kept.
    fn hears_reports(&mut self, key: u64, now: Instant) -> Hears {
        let talks = self
            .standing
            .as_ref()
            .is_some_and(|standing| standing.key() == key && !standing.talk_settled(now));
        match self.hears(key) {
            Hears::Now if talks => Hears::Later,
            hears => hears,
        }
    }

    /// When the agent of the chat `key` can hear the reports of the
    /// subagents it opened.
    pub(super) fn hears(&mut self, key: u64) -> Hears {
        // The standing thread is in no list, and is not gone.
        if !self.standing_is(key) && !self.chats.iter().any(|slot| slot.key == key) {
            return Hears::Never;
        }
        let Some(chat) = self.chat(key) else {
            return Hears::Never;
        };
        match chat.conversation().state() {
            State::Idle => Hears::Now,
            State::Closed if chat.starts_again() => Hears::Now,
            State::Closed => Hears::Never,
            State::Busy | State::Asking | State::Stopping | State::Checking => Hears::Later,
        }
    }

    /// Gives the human the chats the agent of the chat `parent` opened,
    /// as no agent is left to hear of them: one whose report it had not
    /// heard waits for the human, as a turn of theirs that ended would.
    fn orphan(&mut self, parent: u64) {
        let shown = self.shown;
        let mut news = Vec::new();
        for slot in self.chats.iter_mut().chain(&mut self.archived) {
            let Some((of, &mut report)) = slot.whose.reports() else {
                continue;
            };
            if of != parent {
                continue;
            }
            slot.whose = Whose::Human;
            if report != Report::Pending || slot.resolved.is_some() {
                continue;
            }
            if shown != Some(slot.key) {
                slot.unread = true;
            }
            let said = slot
                .chat
                .as_ref()
                .and_then(|chat| chat.conversation().last_said())
                .unwrap_or("The turn ended.");
            news.push(FromDaemon::News {
                key: slot.key,
                name: slot.name.clone(),
                body: said.to_owned(),
            });
        }
        for message in news {
            self.tell_news(message);
        }
    }

    /// What a chat that the agent of the chat `key` opens under it, on
    /// this machine, is to be. It opens in the chat's project, or, for the
    /// standing thread, in the one `within` names (see
    /// [`Self::opens_in`]), set up as `setup` says, kept to what the chat
    /// `key` may do (see [`Setup::opened_by`]). It works where the chat
    /// that opened it does, or in the folder of the project the standing
    /// thread named, unless `within` asks for a worktree, which Cox makes
    /// for it. It talks to the agent `agent` names, or the settings do
    /// (see [`Self::subagent_agent`]).
    ///
    /// # Errors
    ///
    /// When it cannot open, with why.
    pub(super) fn ready_here(
        &self,
        key: u64,
        setup: Setup,
        agent: Option<&str>,
        within: Within,
    ) -> Result<Ready, String> {
        let agent = self.subagent_agent(agent)?;
        let Within::Here { project, worktree } = within else {
            return Err("a chat on another machine opens there".to_owned());
        };
        let project = self.opens_in(key, project.as_deref())?;
        let slot = self.slot(key).ok_or("the chat is gone")?;
        let (mut setup, withheld) = setup.opened_by(slot.setup.as_ref());
        // The folder the opener works in is of its own project.
        let works = slot
            .setup
            .as_ref()
            .filter(|_| slot.project == project)
            .and_then(|setup| setup.folder.clone());
        let worktree = match worktree {
            Some(_) if project == 0 => {
                return Err(
                    "this chat is in no project, so it has no directories to make a worktree of"
                        .to_owned(),
                );
            }
            Some(asked) => Some(Worktree {
                project: self.projects[project].folder.clone(),
                asked,
            }),
            None => {
                setup.folder = works;
                None
            }
        };
        Ok(Ready {
            project,
            setup,
            withheld,
            agent,
            worktree,
        })
    }

    /// Opens the chat `child` under the chat `key`, in the project at
    /// `project`, set up as `setup`, once the folder it works in is there,
    /// marked as its own when it is the `worktree` Cox made for it, and
    /// tells the agent that asked for it how it goes by, or why it did not
    /// open.
    pub(super) fn open_child(
        &mut self,
        key: u64,
        project: usize,
        setup: Setup,
        child: Child,
        worktree: Option<&Path>,
    ) {
        let Child {
            text,
            title,
            agent,
            model,
            withheld,
            asked,
            answer,
        } = child;
        let opened = self.open_under(key, project, &text, setup, agent.as_ref(), model.as_deref());
        let opened = opened.map(|(child, mut opened)| {
            if let Some(slot) = self.slot_mut(child) {
                slot.whose = Whose::opened(Some(key));
            }
            if let Some(made) = worktree
                && let Err(error) = worktrees::claim(made, opened.number)
            {
                tracing::error!("the worktree is not marked as the chat's: {error}");
            }
            let store = Rc::clone(&self.store);
            if let Some(title) = title
                && let Some(slot) = self.slot_mut(child)
            {
                let title: String = title.chars().take(NAME_LENGTH).collect();
                slot.name_as(&title, Named::FirstLine, &store);
                opened.name = title;
            }
            OpenedChat { withheld, ..opened }
        });
        self.child_opened(key, asked, answer, opened);
    }

    /// Tells the agent of the chat `key`, on `answer`, how the chat it
    /// asked for as `asked` says opened, or why it did not.
    pub(super) fn child_opened(
        &mut self,
        key: u64,
        asked: measured::stock::Asked,
        answer: oneshot::Sender<Result<OpenedChat, String>>,
        opened: Result<OpenedChat, String>,
    ) {
        let number = opened.as_ref().ok().map(|opened| opened.number);
        self.subagent_asked(key, asked, number);
        answer.send(opened).ok();
    }

    /// The agent a chat that an agent opens for a subagent talks to: the
    /// one `asked` names, as the agent that opens it named it, or else
    /// the one the settings name for subagents; none for it to talk to
    /// the agent of the chat that opens it, as when the settings name one
    /// Cox does not know.
    ///
    /// # Errors
    ///
    /// When Cox knows no agent `asked` names, with those it knows.
    pub(super) fn subagent_agent(&self, asked: Option<&str>) -> Result<Option<Known>, String> {
        let agents = self.spawns.agents();
        if let Some(asked) = asked {
            return agents.named_as(asked).map(Some).map_err(|why| {
                format!("{why}. Give one of those as `agent`, or leave it out. Nothing was opened.")
            });
        }
        Ok(self.spawns.subagent_agent().and_then(|named| {
            agents
                .named_as(&named)
                .inspect_err(|why| {
                    tracing::error!(
                        "the chat talks to its opener's agent, not the one \
                         \"subagent_agent\" names in settings.json: {why}"
                    );
                })
                .ok()
        }))
    }

    /// Opens a chat under the chat `key`, in the project at `project`,
    /// set up as `setup` says, talking to `agent`, or else to the agent
    /// the chat `key` talks to, on `text`, its agent running with `model`
    /// if given, and answers its key and how it goes by to the agent that
    /// opened it: by the number it is kept by, so a chat that could not be
    /// kept is not started.
    fn open_under(
        &mut self,
        key: u64,
        project: usize,
        text: &str,
        setup: Setup,
        agent: Option<&Known>,
        model: Option<&str>,
    ) -> Result<(u64, OpenedChat), String> {
        let slot = self.slot(key).ok_or("the chat is gone")?;
        let (kept, opened_by) = (slot.kept, slot.name.clone());
        let opened = self.open_in(
            project,
            OpenedBy::Chat { key, kept },
            Some(setup),
            agent.map(|agent| agent.id.as_str()),
        );
        let slot = self.slot(opened).ok_or("the chat did not open")?;
        let number = slot
            .kept
            .ok_or("the chat it opened could not be kept, so it has no number to go by")?
            .number();
        let told = OpenedChat {
            number,
            name: slot.name.clone(),
            withheld: Withheld::default(),
            agent: agent.map(|agent| agent.name.clone()),
        };
        if let Some(chat) = self.chat(opened) {
            if let Some(model) = model {
                chat.run_with(model);
            }
            chat.tell(&opened_by, text);
        }
        Ok((opened, told))
    }

    /// Keeps whose each chat an agent opened is, where it changed: the
    /// report that agent is owed, pending or heard, or that the chat is
    /// the human's alone, so that a coxd that starts goes on from there
    /// and tells the reports left pending.
    pub(super) fn keep_reports(&mut self) {
        let store = Rc::clone(&self.store);
        for slot in self.chats.iter_mut().chain(&mut self.archived) {
            // A copy's is kept with how it stood (see [`Self::keep_mirrors`]).
            if self.mirrors.contains_key(&slot.key) {
                continue;
            }
            let report = slot.whose.report();
            let Some(kept) = slot.kept.filter(|_| report != slot.kept_report) else {
                continue;
            };
            match store.keep_report(kept, report.map(Report::word)) {
                Ok(()) => slot.kept_report = report,
                Err(error) => tracing::error!("whose the chat is is not kept: {error:#}"),
            }
        }
    }
}
