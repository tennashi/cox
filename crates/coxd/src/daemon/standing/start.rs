//! The standing thread is woken as coxd starts again, by itself, to get
//! going what the last coxd left stopped: after an update, a restart or
//! a crash, and as the human logs in. Cox has the chats whose turn it
//! went under go on (see [`super::super::resume`]), and no more: a chat left as
//! it was cut off, one whose turn ended with a command left running
//! behind it, and one stopped half-way through its plan stay stopped
//! with no one to send them a line. The thread's agent is told them, and
//! sends a line to those whose work is not finished.
//!
//! - Only the coxd that serves the human's Cox wakes it so
//!   ([`Daemon::tells_start`]), and only a thread that is there: none is
//!   made for it. `settings.json` turns it off (see
//!   [`crate::settings::Standing`]).
//! - The wake goes once the thread neither works nor asks, and the
//!   human's talk with it has settled, as a wake on the chats does: one
//!   due while the thread goes on with a turn of its own that coxd went
//!   under goes once that ended, and tells how the chats stand then.
//! - It tells the chats Cox had go on, to leave them be, and the chats
//!   that stopped ([`Stood`]): those not marked done nor put away that
//!   do not work now, took no turn since coxd started, and moved within
//!   [`WITHIN`] of the last anything did before it, which is about when
//!   the last coxd went. What a chat ran behind its turn is not kept, so
//!   a chat whose turn ended is told as one that may have: the thread's
//!   agent reads it to tell. Only of a chat an agent opened is it known:
//!   one whose report was heard stays open only while something of it
//!   runs, so one found open as coxd starts ran something. Cox marks
//!   that one done as it first settles, and it is told all the same.
//! - A wake's turn that coxd went under is not gone on with, as a
//!   chat's is: the next start sends the wake anew, as things stand
//!   then, once ([`WOKEN_AGAIN`], [`Under`]), so that a turn that takes
//!   coxd down with it is not sent over and over.
//! - It may end quietly, as a schedule's wake does, when its agent sent
//!   no chat a line and nothing needs the human.

use std::collections::HashMap;
use std::fmt::Write as _;
use std::time::Instant;

use cox_core::entry::{StepsDone, WokenBy, chat_named};
use cox_core::store::{ChatId, Ended, TurnEnd};
use jiff::Timestamp;
use jiff::tz::TimeZone;

use super::super::measured::stock;
use super::super::resume::{Left, Resumed, coxd_went};
use super::super::{Daemon, Report, Slot, State, Whose};
use crate::chats::chat::conversation::Entry;

/// How long before the last coxd went a chat last moved, at most, to be
/// told as one that stopped with it: one that rested for longer ran
/// nothing then, and is left for the human as it was.
const WITHIN: i64 = 24 * 60 * 60 * 1000;

/// How many chats that stopped the thread's agent is told, at most, the
/// last that moved first.
const STOPPED_TOLD: usize = 20;

/// What Cox notes in the thread as it sends the wake on a start anew.
pub const WOKEN_AGAIN: &str = "Cox stopped while the wake on its start ran, and sends it anew.";

/// What a wake on a start asks of the thread's agent, before the chats.
/// It holds none of the words the window tests' fake agent takes for
/// cues that hold a turn or have it ask the human.
const GET_GOING: &str = "Cox wakes you on this by itself, each time it starts again: after an \
    update, a restart or a crash, and as the human logs in. What ran as the last Cox stopped \
    went with it: a turn under way was cut off, and so was whatever a chat had left running \
    behind its turn, as a command, a watch on CI or a subagent's work, though its turn had \
    ended. Cox has the chats whose turn it went under go on by itself; every other chat \
    stays as it stopped until a line reaches it. Get going again what was left unfinished. \
    Of each chat below that stopped, tell from what is said here, or else from the end of \
    the chat, read with read_chat, whether work of it is left. Send each that has work left \
    a line with agent_continue, giving its number as `chat`, which says that Cox stopped and \
    started again, what of its work went with that, and to check how things stand before it \
    redoes anything. Send no line to a chat Cox had go on, nor to one whose work is \
    finished and is only left for the human to read, nor to one that stopped for the human \
    to decide something: tell the human of that one instead. A chat another chat opened \
    reports to that chat, so when both stopped, send the line to the one that opened it. \
    Then tell the human which chats you sent a line, each by its title and its project, \
    and what needs them.";

/// What the standing thread is yet to be told of this start of coxd.
#[derive(Debug)]
pub(in crate::daemon) struct Starting {
    /// When a chat last moved before coxd started, in milliseconds since
    /// the epoch: about when the last coxd went.
    before: i64,
    /// What came of each chat the last coxd went under, by its key.
    resumed: Vec<(u64, Resumed)>,
    /// The chats an agent opened that were not done as coxd started,
    /// though that agent had heard their report and they show the human
    /// nothing, by their keys: something of each ran on behind its turn
    /// as the last coxd went. Read before coxd first settles, which
    /// marks them done, as nothing of them runs now.
    behind: Vec<u64>,
}

impl Starting {
    /// Keeps that the chat `key`, whose turn the last coxd went under,
    /// came to `came`.
    pub(in crate::daemon) fn resumed(&mut self, key: u64, came: Resumed) {
        self.resumed.push((key, came));
    }

    fn came(&self, key: u64) -> Option<Resumed> {
        self.resumed
            .iter()
            .find(|(resumed, _)| *resumed == key)
            .map(|(_, came)| *came)
    }
}

/// Which wake on a start the last coxd went under the turn of.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Under {
    /// One sent as coxd started: it is sent anew.
    First,
    /// One sent anew already: none is sent again.
    Anew,
}

/// How a chat that stopped with the last coxd stands, as the thread's
/// agent is told it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) enum Stood {
    /// Cox went under its turn, and did not have it go on.
    CutByCox(Resumed),
    /// Its turn was cut off before Cox went, as a limit ended it.
    CutOff(TurnEnd),
    /// Its turn ended and the agent that opened it heard its report,
    /// yet Cox had not marked it done: something of it ran still. Cox
    /// marked it done as it started.
    Behind,
    /// Its turn ended.
    Rested,
}

impl Stood {
    /// How the chat of `slot` stood, which came to `came` as coxd
    /// started if the last coxd went under its turn, and ran on `behind`
    /// its report if it did. Nothing of one that did not stop: one whose
    /// report its opener is yet to be told, which Cox tells by itself,
    /// and one that stays open with a page for the human to look at.
    fn of(slot: &Slot, came: Option<Resumed>, behind: bool) -> Option<Self> {
        if let Some(end) = slot.cut_off() {
            return Some(match came {
                Some(came) => Self::CutByCox(came),
                None if coxd_went(&end) => Self::CutByCox(Resumed::NotSent),
                None => Self::CutOff(end),
            });
        }
        match slot.whose {
            Whose::Agent {
                report: Report::Pending,
                ..
            } => None,
            Whose::Agent {
                report: Report::Heard,
                ..
            } => behind.then_some(Self::Behind),
            Whose::Agent {
                report: Report::Working,
                ..
            }
            | Whose::Human => Some(Self::Rested),
        }
    }

    /// The order the chats are told in: those known to be cut first.
    const fn rank(&self) -> u8 {
        match self {
            Self::CutByCox(_) => 0,
            Self::CutOff(_) => 1,
            Self::Behind => 2,
            Self::Rested => 3,
        }
    }

    fn told(&self) -> String {
        match self {
            Self::CutByCox(Resumed::Left(Left::Asks)) => "Cox stopped under its turn, and did \
                not have it go on: it had put something to the human that they did not answer"
                .to_owned(),
            Self::CutByCox(Resumed::Left(Left::Again)) => "Cox stopped under its turn twice, the \
                second time under the turn that had it go on, and did not have it go on again"
                .to_owned(),
            Self::CutByCox(_) => "Cox stopped under its turn, and the line that has it go on \
                did not reach its agent"
                .to_owned(),
            Self::CutOff(end) => {
                let how = match end.how {
                    Ended::Limited => "its agent's account reached a usage limit",
                    Ended::Failed => "it failed",
                    Ended::Closed => "its agent closed under it",
                    Ended::TooLong => "its reply grew too long",
                    Ended::TooManyRequests => "its agent made too many requests",
                    _ => "for a reason Cox does not know",
                };
                match end.why.as_deref().map(str::trim) {
                    Some(why) if !why.is_empty() => {
                        format!("its turn was cut off before Cox stopped: {how} ({why})")
                    }
                    _ => format!("its turn was cut off before Cox stopped: {how}"),
                }
            }
            Self::Behind => "its turn had ended and the chat that opened it had heard its \
                report, yet Cox had not marked it done: something of it ran still behind its \
                turn, and went with Cox, which marked the chat done as it started; a line \
                reopens it"
                .to_owned(),
            Self::Rested => "its turn had ended; whatever it had left running behind its turn \
                went with Cox"
                .to_owned(),
        }
    }
}

/// A chat the wake on a start tells of.
struct Told<'a> {
    slot: &'a Slot,
    /// Its project's name, if it is of one of the human's.
    project: Option<&'a str>,
    /// The chat that opened it, if one did.
    opener: Option<&'a Slot>,
}

impl Told<'_> {
    /// The chat by its title, its number, its project and the chat that
    /// opened it, as a row starts.
    fn named(&self, thread: u64) -> Option<String> {
        let mut told = format!(
            "- \"{}\" (chat {}), ",
            self.slot.name,
            self.slot.kept?.number()
        );
        match self.project {
            Some(project) => {
                let _ = write!(told, "in {project}");
            }
            None => told.push_str("in no project"),
        }
        match self.opener {
            Some(opener) if opener.key == thread => told.push_str(", which you opened"),
            Some(opener) => {
                if let Some(kept) = opener.kept {
                    let _ = write!(
                        told,
                        ", opened from \"{}\" (chat {})",
                        opener.name,
                        kept.number()
                    );
                }
            }
            None => {}
        }
        Some(told)
    }
}

/// Whether a turn of the chat of `slot` ended since coxd started: a line
/// reached it, so it did not stay as the last coxd left it.
fn turned(slot: &Slot) -> bool {
    slot.chat
        .as_ref()
        .is_some_and(|chat| chat.conversation().last_turn().is_some())
}

fn clock(at: i64, zone: &TimeZone) -> String {
    Timestamp::from_millisecond(at).map_or_default(|at| {
        at.to_zoned(zone.clone())
            .strftime("%Y-%m-%d %H:%M")
            .to_string()
    })
}

/// The line of the wake on a start that goes at `now`: what it asks
/// ([`GET_GOING`]), then `went_on`, the rows of the chats Cox had go on,
/// and `stopped`, those of the chats that stopped, `more` of which are
/// left out.
fn line(now: &jiff::Zoned, went_on: &[String], stopped: &[String], more: usize) -> String {
    let mut line = format!(
        "Woken as Cox started again, at {}.\n\n{GET_GOING}",
        clock(now.timestamp().as_millisecond(), now.time_zone())
    );
    if !went_on.is_empty() {
        let _ = write!(
            line,
            "\n\nChats Cox had go on by itself as it started, each with a line that says so, \
             and how each stands now. Leave these be:\n\n{}",
            went_on.join("\n")
        );
    }
    if stopped.is_empty() {
        line.push_str(
            "\n\nNo other chat of the human's stopped with the last Cox: none that is not \
             marked done moved within a day before it went and rests now.",
        );
    } else {
        let _ = write!(
            line,
            "\n\nChats that stopped with the last Cox, and do not work now: not marked done, \
             each by its title, as the human sees it, the number read_chat and agent_continue \
             take, and its project, with how it stopped and when it last moved:\n\n{}",
            stopped.join("\n")
        );
        if more > 0 {
            let _ = write!(
                line,
                "\n\nAnd {more} more that stopped so, which moved before these, left out."
            );
        }
    }
    line
}

impl Daemon {
    /// Has the standing thread woken on this start of coxd (see
    /// [`self`]). The coxd that serves the human's Cox says so before it
    /// serves; a daemon made otherwise, as for a test of the window,
    /// wakes none.
    pub(in crate::daemon) fn tells_start(&mut self) {
        let before = self
            .every()
            .map(|slot| slot.active)
            .max()
            .unwrap_or_else(|| Timestamp::now().as_millisecond());
        let heard = |slot: &&Slot| {
            matches!(
                slot.whose,
                Whose::Agent {
                    report: Report::Heard,
                    ..
                }
            )
        };
        let behind = self
            .chats
            .iter()
            .filter(heard)
            .filter(|slot| slot.resolved.is_none() && !self.shows(slot).any())
            .map(|slot| slot.key)
            .collect();
        self.starting = Some(Starting {
            before,
            resumed: Vec::new(),
            behind,
        });
    }

    /// Wakes the standing thread on this start of coxd, while that is
    /// yet to go, when the thread neither works nor asks and the human's
    /// talk with it has settled: tried as coxd starts, once the chats it
    /// went under went on, and on each minute's pass after, until it
    /// went. It never goes when there is no thread, when the human
    /// turned it off, or when the last coxd went under such a wake's
    /// turn that was itself sent anew.
    pub(in crate::daemon) fn wake_on_start(&mut self, now: Instant, at: &jiff::Zoned) {
        if self.starting.is_none() {
            return;
        }
        let Some(key) = self.standing.as_ref().map(super::super::Standing::key) else {
            tracing::debug!("no wake on the start: there is no standing thread");
            self.starting = None;
            return;
        };
        if !crate::settings::standing().start {
            tracing::debug!("no wake on the start: the human turned it off");
            self.starting = None;
            return;
        }
        let came = self
            .starting
            .as_ref()
            .and_then(|starting| starting.came(key));
        let cut = self
            .standing
            .as_ref()
            .is_some_and(|standing| standing.slot().cut_off().is_some());
        let free = self
            .standing
            .as_ref()
            .is_some_and(|standing| standing.wakeable(now) && standing.talk_settled(now));
        // A thread left as it asked the human something stays so until a
        // line of theirs starts a turn of it.
        let asks = cut && came == Some(Resumed::Left(Left::Asks));
        if !free || asks {
            tracing::debug!("the wake on the start waits: the standing thread is not free");
            self.wake_due(stock::Wakes::Start, "", stock::Due::Waits);
            return;
        }
        let under = self.went_under_wake(key);
        if under == Some(Under::Anew) {
            tracing::warn!("no wake on the start: Cox went under the last two");
            self.starting = None;
            return;
        }
        // Its agent starts first, as for a schedule's wake.
        let _ = self.start_again(key);
        if under.is_some()
            && let Some(chat) = self.chat(key)
        {
            chat.note(WOKEN_AGAIN.to_owned());
        }
        let brief = self.standing_brief(key, at.time_zone());
        let (went_on, stopped, named, more) = self.stopped_told(key, now, at.time_zone());
        let Some(standing) = &self.standing else {
            return;
        };
        let line = line(at, &went_on, &stopped, more);
        let waking = standing.wake_on_start(line, named, at, &brief);
        let went = self
            .chat(key)
            .is_some_and(|chat| chat.woken(waking.wake.clone()));
        if !went {
            tracing::warn!(
                "the wake on the start did not go: the standing thread's agent takes no line"
            );
            self.wake_due(stock::Wakes::Start, "", stock::Due::Failed);
            return;
        }
        tracing::info!(
            went_on = went_on.len(),
            stopped = stopped.len(),
            "the start wakes the standing thread"
        );
        self.wake_due(stock::Wakes::Start, "", stock::Due::Went);
        self.starting = None;
        if let Some(standing) = &mut self.standing {
            standing.told(&waking.projects);
        }
    }

    /// Whether the last turn of the thread `key` is a wake on a start
    /// that no end is kept of, which coxd went under, and whether that
    /// wake was itself sent anew, as a note of Cox's before it says. The
    /// store tells no turn a wake started as cut off, so it is read
    /// here, from when the wake was said and when a turn last ended.
    fn went_under_wake(&mut self, key: u64) -> Option<Under> {
        let kept = self.slot(key)?.kept?;
        let ended = self
            .store
            .turns(kept)
            .inspect_err(|error| tracing::error!("the thread's turns cannot be read: {error:#}"))
            .ok()?
            .last()
            .map(|end| end.at);
        let conversation = self.chat(key)?.conversation();
        let entries = conversation.entries();
        let line = entries.iter().rposition(|entry| {
            matches!(
                entry,
                Entry::Human(_) | Entry::Cox(_) | Entry::Wake(_) | Entry::Reports(_)
            )
        })?;
        let Entry::Wake(wake) = &entries[line] else {
            return None;
        };
        let said = conversation.times().get(line).copied().flatten()?;
        if !matches!(wake.by, WokenBy::Start { .. }) || ended.is_some_and(|ended| ended >= said) {
            return None;
        }
        let anew = entries[..line]
            .iter()
            .rev()
            .map_while(|entry| match entry {
                Entry::Aside(note) => Some(note),
                _ => None,
            })
            .any(|note| note == WOKEN_AGAIN);
        Some(if anew { Under::Anew } else { Under::First })
    }

    /// What the wake on this start tells the thread `key` of the chats
    /// at `now`, in the time of `zone`: the rows of those Cox had go on,
    /// with how each stands now, and of those that stopped, the last
    /// that moved first among those that stopped alike, [`STOPPED_TOLD`]
    /// at most, each as the human knows it, for the thread's ruler, and
    /// how many more stopped.
    fn stopped_told(
        &self,
        thread: u64,
        now: Instant,
        zone: &TimeZone,
    ) -> (Vec<String>, Vec<String>, Vec<String>, usize) {
        let Some(starting) = &self.starting else {
            return (Vec::new(), Vec::new(), Vec::new(), 0);
        };
        let plans: HashMap<ChatId, StepsDone> = self
            .store
            .plans()
            .inspect_err(|error| tracing::error!("the chats' plans cannot be read: {error:#}"))
            .unwrap_or_default()
            .into_iter()
            .map(|plan| (plan.chat, StepsDone::count(&plan.steps)))
            .collect();
        let told = |slot| {
            let slot: &Slot = slot;
            let project = self
                .projects
                .get(slot.project)
                .filter(|project| project.id.is_some())
                .map(|project| project.name.as_str());
            Told {
                slot,
                project,
                opener: slot.parent.and_then(|parent| self.slot(parent)),
            }
        };
        let open = || {
            self.chats.iter().filter(|slot| {
                (slot.resolved.is_none() || starting.behind.contains(&slot.key))
                    && slot.kept.is_some()
                    && !self.mirrors.contains_key(&slot.key)
            })
        };
        let went_on: Vec<String> = open()
            .filter(|slot| starting.came(slot.key) == Some(Resumed::WentOn))
            .filter_map(|slot| {
                let stands = if slot.state == State::Asking {
                    "asks the human"
                } else if slot.at_work(now) {
                    "at work"
                } else {
                    "its turn ended since"
                };
                Some(format!("{}: {stands}.", told(slot).named(thread)?))
            })
            .collect();
        let mut stopped: Vec<(&Slot, Stood)> = open()
            .filter(|slot| starting.came(slot.key) != Some(Resumed::WentOn))
            .filter(|slot| slot.active >= starting.before - WITHIN)
            .filter(|slot| slot.state != State::Asking && !slot.at_work(now) && !turned(slot))
            .filter_map(|slot| {
                let behind = starting.behind.contains(&slot.key);
                Some((slot, Stood::of(slot, starting.came(slot.key), behind)?))
            })
            .collect();
        stopped.sort_by_key(|(slot, stood)| (stood.rank(), std::cmp::Reverse(slot.active)));
        let more = stopped.len().saturating_sub(STOPPED_TOLD);
        stopped.truncate(STOPPED_TOLD);
        let (rows, named): (Vec<String>, Vec<String>) = stopped
            .iter()
            .filter_map(|(slot, stood)| {
                let chat = told(slot);
                let mut row = format!("{}: {}.", chat.named(thread)?, stood.told());
                if let Some(steps) = slot.kept.and_then(|kept| plans.get(&kept))
                    && steps.of > 0
                    && !steps.finished()
                {
                    let _ = write!(
                        row,
                        " Of the {} steps of its plan, {} are done.",
                        steps.of, steps.done
                    );
                }
                let _ = write!(row, " It last moved at {}.", clock(slot.active, zone));
                Some((row, chat_named(&slot.name, chat.project)))
            })
            .unzip();
        (went_on, rows, named, more)
    }
}

#[cfg(test)]
mod tests {
    use super::GET_GOING;

    #[test]
    fn what_the_wake_asks_holds_no_word_the_fake_agent_takes_for_a_cue_that_holds_a_turn() {
        for said in [
            "read_chat",
            "agent_continue",
            "Cox had go on",
            "before it redoes anything",
            "tell the human",
        ] {
            assert!(GET_GOING.contains(said), "{said:?}");
        }
        for cue in ["wait", "questions", "permission"] {
            assert!(
                !GET_GOING
                    .split(|c: char| !c.is_alphabetic())
                    .any(|word| word.to_lowercase().starts_with(cue)),
                "{cue}"
            );
        }
    }
}
