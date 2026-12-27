//! What the telemetry is told of what Cox does by itself: the subagents
//! the agents ask for, the schedules and the wakes of the standing thread
//! that come due, and, once a minute, how many of each thing there are
//! now, as the subagents at work, the pull requests Cox reads and the
//! other machines it reaches.
//!
//! A gauge tells its last value until it is set again, so [`Stock`] keeps
//! what each was told: only what changed is set, and what is no more is
//! set to none.

use std::collections::{BTreeMap, HashMap, HashSet};
use std::time::Instant;

use cox_core::store::ResolvedBy;

use super::super::Daemon;
use crate::agent::mcp::Within;
use crate::chats::chat::handover::{Brief, Handover};
use crate::daemon::peers::machines::{Down, Reached};
use crate::host::telemetry::instruments::PROJECT;
use crate::host::telemetry::{Counter, Gauge, Histogram, Telemetry};

/// How many of something there are, by the values of a gauge's labels.
type Counts = BTreeMap<Vec<String>, u32>;

/// What the telemetry was told of how the automation stands, and what is
/// kept to tell it more.
#[derive(Default)]
pub(in crate::daemon) struct Stock {
    /// What each gauge was last told, by its place among the gauges and
    /// the values of its labels.
    told: BTreeMap<(usize, Vec<String>), u32>,
    /// When each subagent opened in this run was opened, by its key,
    /// until it is marked done.
    subagents: HashMap<u64, Instant>,
    /// The schedules and the wakes that are due and wait, each counted
    /// once for as long as it waits.
    waiting: HashSet<String>,
}

impl Stock {
    /// Tells `telemetry` that `gauge` holds `now`: what changed since it
    /// was last told, and none for what it was told that is no more.
    fn tell(&mut self, telemetry: &Telemetry, gauge: Gauge, now: &Counts) {
        let of = gauge as usize;
        let gone: Vec<_> = self
            .told
            .keys()
            .filter(|(told, labels)| *told == of && !now.contains_key(labels))
            .cloned()
            .collect();
        for key in gone {
            set(telemetry, gauge, &key.1, 0);
            self.told.remove(&key);
        }
        for (labels, count) in now {
            let key = (of, labels.clone());
            if self.told.get(&key) != Some(count) {
                set(telemetry, gauge, labels, *count);
                self.told.insert(key, *count);
            }
        }
    }

    /// Tells `telemetry` none of what was told of each project that is
    /// `gone`, while it still tells the project by its name.
    pub(in crate::daemon) fn forget(&mut self, telemetry: &Telemetry, gone: impl Fn(&str) -> bool) {
        self.told.retain(|(of, labels), _| {
            let gauge = Gauge::ALL[*of];
            let of_project = gauge.spec().labels.first() == Some(&&PROJECT);
            let forgotten = of_project && labels.first().is_some_and(|project| gone(project));
            if forgotten {
                set(telemetry, gauge, labels, 0);
            }
            !forgotten
        });
    }

    /// What `gauge` was last told for the values `labels` of its labels.
    #[cfg(test)]
    pub(in crate::daemon) fn told(&self, gauge: Gauge, labels: &[&str]) -> Option<u32> {
        let labels = labels.iter().map(|label| (*label).to_owned()).collect();
        self.told.get(&(gauge as usize, labels)).copied()
    }

    /// Whether `what`, which is due and waits, was not waiting before.
    fn waits(&mut self, what: String) -> bool {
        self.waiting.insert(what)
    }

    /// `what` waits no more.
    fn went(&mut self, what: &str) {
        self.waiting.remove(what);
    }
}

fn set(telemetry: &Telemetry, gauge: Gauge, labels: &[String], count: u32) {
    let labels: Vec<&str> = labels.iter().map(String::as_str).collect();
    telemetry.set(gauge, f64::from(count), &labels);
}

/// How an agent asked for a subagent.
#[derive(Clone, Copy)]
pub(in crate::daemon) struct Asked {
    machine: bool,
    worktree: bool,
    /// How much the agent said, for one whose handover is told as it
    /// opens: one asked to run on another machine was told as it was
    /// asked for.
    brief: Option<Brief>,
}

impl Asked {
    /// On another machine, which makes a worktree for it.
    pub(in crate::daemon) const AWAY: Self = Self {
        machine: true,
        worktree: true,
        brief: None,
    };

    /// On this machine, as `within` says, saying as much as `brief` says.
    pub(in crate::daemon) fn here(within: &Within, brief: Brief) -> Self {
        Self {
            brief: Some(brief),
            machine: false,
            worktree: matches!(
                within,
                Within::Here {
                    worktree: Some(_),
                    ..
                }
            ),
        }
    }
}

/// What woke, or is to wake, the standing thread.
#[derive(Clone, Copy)]
pub(in crate::daemon) enum Wakes {
    Schedule,
    Booked,
    Chats,
    Start,
}

impl Wakes {
    const fn word(self) -> &'static str {
        match self {
            Self::Schedule => "schedule",
            Self::Booked => "booked",
            Self::Chats => "chats",
            Self::Start => "start",
        }
    }
}

/// What came of a wake that was due.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(in crate::daemon) enum Due {
    /// It went.
    Went,
    /// It waits, as for the thread to be free.
    Waits,
    /// It did not go, the thread's agent taking no line, and is tried
    /// again.
    Failed,
}

/// How home stands with a machine, as the telemetry names it.
const fn stands(reached: &Reached) -> &'static str {
    match reached {
        Reached::Untried => "untried",
        Reached::Up(_) => "up",
        Reached::Down { why, .. } => match why {
            Down::NotListed(_) | Down::Unreachable(_) => "unreachable",
            Down::NoCox(_) => "no_cox",
            Down::NotListening(_) => "not_listening",
            Down::TooFarApart(_) => "too_far_apart",
        },
    }
}

/// The ways [`stands`] names, each told, with none for one no machine
/// stands in.
const STANDS: [&str; 6] = [
    "untried",
    "up",
    "unreachable",
    "no_cox",
    "not_listening",
    "too_far_apart",
];

impl Daemon {
    /// What the telemetry tells the project at `index` as.
    fn project_told(&self, index: usize) -> String {
        self.telemetry
            .project(&self.projects[index].name)
            .into_owned()
    }

    /// Notes, for the telemetry, that the agent of the chat `parent`
    /// asked for a subagent, saying as much as `brief` says, which opened
    /// here as the chat numbered `child`, if it did: under the turn of
    /// `parent` that runs, with what that turn did before. Answers the
    /// handover, for the subagent's first turn to tell.
    pub(in crate::daemon) fn hands(
        &mut self,
        parent: u64,
        brief: Brief,
        child: Option<i64>,
    ) -> Option<Handover> {
        let chat = self.slot_mut(parent)?.chat.as_mut()?;
        Some(chat.hands(brief, child))
    }

    /// Counts that the agent of the chat `parent` asked for a subagent as
    /// `how` says, which opened as the chat kept as `number`, or did
    /// not: of the project the subagent is in, or else of its parent's.
    pub(in crate::daemon) fn subagent_asked(
        &mut self,
        parent: u64,
        how: Asked,
        number: Option<i64>,
    ) {
        let child = number.and_then(|number| {
            self.every()
                .find(|slot| slot.kept.is_some_and(|kept| kept.number() == number))
        });
        let project = child.or_else(|| self.slot(parent)).map(|slot| slot.project);
        let child = child.map(|slot| slot.key);
        if let Some(brief) = how.brief {
            let handover = self.hands(parent, brief, number.filter(|_| child.is_some()));
            if let (Some(child), Some(handover)) = (child, handover)
                && let Some(chat) = self.slot_mut(child).and_then(|slot| slot.chat.as_mut())
            {
                chat.opened_by(handover);
            }
        }
        if !self.telemetry.on() {
            return;
        }
        if let Some(child) = child {
            self.stock.subagents.insert(child, Instant::now());
        }
        // The subagent's first turn names the turn that asked for it. It
        // is not under it: the subagent may work on after that turn ends.
        let asked_in = self
            .slot(parent)
            .and_then(|slot| slot.chat.as_ref()?.turn_traced());
        if let (Some(child), Some(asked_in)) = (child, asked_in)
            && let Some(chat) = self.slot_mut(child).and_then(|slot| slot.chat.as_mut())
        {
            chat.led_by(asked_in);
        }
        let project = project.map_or_default(|project| self.projects[project].name.clone());
        self.telemetry.count(
            Counter::SubagentOpens,
            &[
                &project,
                if how.machine { "machine" } else { "here" },
                if how.worktree { "yes" } else { "no" },
                if child.is_some() { "opened" } else { "failed" },
            ],
        );
    }

    /// Records how long the subagent `key` lasted, as it is marked done
    /// by `by`, if it is one an agent opened in this run.
    pub(in crate::daemon) fn subagent_done(&mut self, key: u64, by: ResolvedBy) {
        let Some(since) = self.stock.subagents.remove(&key) else {
            return;
        };
        let Some(slot) = self.slot(key) else {
            return;
        };
        let by = match by {
            ResolvedBy::Human => "human",
            ResolvedBy::Agent => "agent",
        };
        self.telemetry.seconds(
            Histogram::SubagentDuration,
            since,
            &[&self.projects[slot.project].name, by],
        );
    }

    /// Counts that the schedule `id`, which opens a chat in the project
    /// at `project`, if Cox knows it, was due, and `ran`, or waits for
    /// the chat of its last run: once for as long as it waits.
    pub(in crate::daemon) fn schedule_due(&mut self, id: &str, project: Option<usize>, ran: bool) {
        let waiting = format!("run {id}");
        let result = if ran {
            self.stock.went(&waiting);
            "ran"
        } else if self.stock.waits(waiting) {
            "waited"
        } else {
            return;
        };
        let project = project.map_or_default(|project| self.projects[project].name.clone());
        self.telemetry
            .count(Counter::ScheduleRuns, &[&project, result]);
    }

    /// Counts what came of the wake of the standing thread `id`, of the
    /// kind `by`, which was due: once for as long as it waits, or does
    /// not go.
    pub(in crate::daemon) fn wake_due(&mut self, by: Wakes, id: &str, came: Due) {
        let waits = format!("waits {} {id}", by.word());
        let fails = format!("fails {} {id}", by.word());
        let result = match came {
            Due::Went => {
                self.stock.went(&waits);
                self.stock.went(&fails);
                "woke"
            }
            Due::Waits if self.stock.waits(waits) => "waited",
            Due::Failed if self.stock.waits(fails) => "failed",
            Due::Waits | Due::Failed => return,
        };
        self.telemetry
            .count(Counter::StandingWakes, &[by.word(), result]);
    }

    /// Tells the telemetry how many subagents are at work at `now`, how
    /// many pull requests Cox reads, how many wakes the standing thread
    /// booked, and how Cox stands with the other machines.
    pub(in crate::daemon) fn take_stock(&mut self, now: Instant) {
        if !self.telemetry.on() {
            return;
        }
        let mut at_work = Counts::new();
        for slot in self.chats.iter().chain(&self.archived) {
            if slot.parent.is_some() && slot.at_work(now) {
                *at_work
                    .entry(vec![self.project_told(slot.project)])
                    .or_default() += 1;
            }
        }
        let mut pulls = Counts::new();
        for watch in self.watches.values() {
            let Some((project, state, checks)) = watch.stands() else {
                continue;
            };
            let project = self
                .projects
                .iter()
                .position(|known| known.id == project && !known.deleted)
                .map_or_else(
                    || crate::host::telemetry::instruments::OTHER.to_owned(),
                    |project| self.project_told(project),
                );
            *pulls
                .entry(vec![project, state.to_owned(), checks.to_owned()])
                .or_default() += 1;
        }
        let mut machines = Counts::new();
        let reached = self
            .machines
            .as_ref()
            .map_or_default(|machines| machines.all_reached());
        if !reached.is_empty() {
            machines.extend(STANDS.map(|stands| (vec![stands.to_owned()], 0)));
        }
        for reached in &reached {
            *machines
                .entry(vec![stands(reached).to_owned()])
                .or_default() += 1;
        }
        let owed = self
            .store
            .away()
            .inspect_err(|error| tracing::error!("the chats away cannot be read: {error:#}"))
            .map_or(0, |copies| copies.iter().filter(|copy| copy.owes).count());
        let booked = self
            .standing
            .as_ref()
            .map(super::super::Standing::booked_wakes);
        let none = Vec::new();
        let one =
            |count: usize| Counts::from([(none.clone(), count.try_into().unwrap_or(u32::MAX))]);
        let (stock, telemetry) = (&mut self.stock, &self.telemetry);
        stock.tell(telemetry, Gauge::SubagentsAtWork, &at_work);
        stock.tell(telemetry, Gauge::Pulls, &pulls);
        stock.tell(telemetry, Gauge::Machines, &machines);
        stock.tell(telemetry, Gauge::MachineOrders, &one(owed));
        if let Some(booked) = booked {
            stock.tell(telemetry, Gauge::BookedWakes, &one(booked));
        }
    }
}
