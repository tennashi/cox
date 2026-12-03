//! What a chat's agent does, measured for the telemetry: how long its
//! turns take and how they end, how long until it first says something,
//! its tool calls, what it asks and how long the human takes to answer,
//! what it spends, and whether it starts.
//!
//! A [`Meter`] hears what the chat hears of its agent, and what the chat
//! sends it, and keeps what it [`Measured`]. It knows neither the chat's
//! project nor where the telemetry goes: the daemon, which knows both,
//! takes what was measured as it settles and records it.

use std::collections::HashMap;
use std::time::{Duration, Instant};

use cox_acp::{CompactionTrigger, Microdollars, StopReason, Tokens, ToolKind};
use cox_core::entry::{CheckState, ToolCallResult};
use cox_core::store::Ended;

use crate::agent::{AgentEvent, Opened};
use crate::telemetry::{Counter, Histogram, Telemetry};
use crate::trigger::{By, Scope};

/// What an agent asks that waits for an answer.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Asked {
    Permission,
    Question,
}

impl Asked {
    const fn word(self) -> &'static str {
        match self {
            Self::Permission => "permission",
            Self::Question => "question",
        }
    }
}

/// One thing a [`Meter`] measured.
#[derive(Clone, Debug, PartialEq)]
pub enum Measured {
    /// The agent's session opened, `took` after Cox started the agent.
    Started { how: &'static str, took: Duration },
    /// The agent did not start.
    NotStarted,
    /// A turn ended as `ended` says, `took` after its line was sent.
    Turn { ended: Ended, took: Duration },
    /// The agent first said or did something this long after a turn's
    /// line was sent.
    FirstOutput(Duration),
    /// A tool call ended.
    ToolCall {
        kind: Option<ToolKind>,
        result: ToolCallResult,
        took: Duration,
    },
    /// The agent asked, and the human is to answer, or, with `by_policy`,
    /// the chat's setup answered in their place.
    Asks { asked: Asked, by_policy: bool },
    /// What the agent asked the human was `answered` or not after it
    /// `waited` this long.
    Waited {
        asked: Asked,
        answered: bool,
        waited: Duration,
    },
    /// A turn spent these tokens.
    Tokens(Tokens),
    /// The chat's sessions cost this much more.
    Cost(Microdollars),
    /// The agent told how full its context is, as a share of the whole.
    Context(f64),
    /// The agent compacted its context.
    Compacted {
        trigger: Option<CompactionTrigger>,
        failed: bool,
    },
    /// Something of the chat, which this names, could not be kept in the
    /// store.
    NotKept(&'static str),
    /// A trigger started to run on what happened in the chat.
    Fired {
        on: &'static str,
        by: &'static str,
        scope: Scope,
    },
    /// A trigger's run ended as `state` says, `took` after it started.
    TriggerRan {
        by: &'static str,
        state: CheckState,
        took: Duration,
    },
}

impl Measured {
    /// Records it to `telemetry`, as of the project named `project`.
    pub fn record(&self, telemetry: &Telemetry, project: &str) {
        let yes_no = |yes| if yes { "yes" } else { "no" };
        match *self {
            Self::Started { how, took } => {
                telemetry.record(
                    Histogram::StartDuration,
                    took.as_secs_f64(),
                    &[project, how],
                );
            }
            Self::NotStarted => telemetry.count(Counter::StartFailures, &[project]),
            Self::Turn { ended, took } => telemetry.record(
                Histogram::TurnDuration,
                took.as_secs_f64(),
                &[project, ended.word()],
            ),
            Self::FirstOutput(took) => {
                telemetry.record(Histogram::TurnFirstOutput, took.as_secs_f64(), &[project]);
            }
            Self::ToolCall { kind, result, took } => {
                let tool = kind.map_or("", ToolKind::name);
                let result = match result {
                    ToolCallResult::Completed => "completed",
                    ToolCallResult::Failed => "failed",
                    ToolCallResult::Cancelled => "cancelled",
                };
                telemetry.count(Counter::ToolCalls, &[project, tool, result]);
                telemetry.record(Histogram::ToolDuration, took.as_secs_f64(), &[tool]);
            }
            Self::Asks { asked, by_policy } => {
                let by = if by_policy { "policy" } else { "human" };
                telemetry.count(Counter::Asks, &[project, asked.word(), by]);
            }
            Self::Waited {
                asked,
                answered,
                waited,
            } => telemetry.record(
                Histogram::HumanWait,
                waited.as_secs_f64(),
                &[project, asked.word(), yes_no(answered)],
            ),
            Self::Tokens(tokens) => {
                for (token, spent) in [
                    ("input", tokens.input),
                    ("output", tokens.output),
                    ("cache_read", tokens.cache_read),
                    ("cache_write", tokens.cache_write),
                ] {
                    #[expect(
                        clippy::cast_precision_loss,
                        reason = "a turn spends far fewer tokens than a float holds whole"
                    )]
                    telemetry.add(Counter::Tokens, spent as f64, &[project, token]);
                }
            }
            Self::Cost(cost) => telemetry.add(Counter::Cost, cost.dollars(), &[project]),
            Self::Context(share) => telemetry.record(Histogram::ContextUsed, share, &[project]),
            Self::Compacted { trigger, failed } => {
                let trigger = match trigger {
                    Some(CompactionTrigger::Idle) => "idle",
                    Some(CompactionTrigger::Automatic) => "automatic",
                    Some(CompactionTrigger::Manual) => "manual",
                    None => "",
                };
                let result = if failed { "failed" } else { "completed" };
                telemetry.count(Counter::Compactions, &[project, trigger, result]);
            }
            Self::NotKept(what) => telemetry.count(Counter::StoreFailures, &[what]),
            Self::Fired { on, by, scope } => {
                let scope = match scope {
                    Scope::Project => "project",
                    Scope::Global => "global",
                };
                telemetry.count(Counter::TriggerFires, &[project, on, by, scope]);
            }
            Self::TriggerRan { by, state, took } => {
                let result = match state {
                    CheckState::Passed => "passed",
                    CheckState::Failed => "failed",
                    CheckState::Broken => "broken",
                    // A run that has not ended is not measured.
                    CheckState::Waiting | CheckState::Running => return,
                };
                telemetry.record(
                    Histogram::TriggerRunDuration,
                    took.as_secs_f64(),
                    &[by, result],
                );
            }
        }
    }
}

/// What runs a trigger, as the telemetry names it.
#[must_use]
pub const fn run_by(by: &By) -> &'static str {
    match by {
        By::Shell => "shell",
        By::This => "this",
        By::New { .. } => "new",
        By::Standing => "standing",
    }
}

/// How a turn the agent ended for `reason` ended, as Cox keeps it.
#[must_use]
pub const fn ended_for(reason: StopReason) -> Ended {
    match reason {
        StopReason::EndTurn => Ended::Done,
        StopReason::Cancelled => Ended::Stopped,
        StopReason::MaxTokens => Ended::TooLong,
        StopReason::MaxTurnRequests => Ended::TooManyRequests,
        StopReason::Refusal => Ended::Refused,
        StopReason::Other => Ended::Other,
    }
}

/// A turn that runs.
#[derive(Debug)]
struct Turn {
    since: Instant,
    /// Whether the agent said or did anything in it yet.
    said: bool,
}

/// What measures one chat's agent.
#[derive(Debug, Default)]
pub struct Meter {
    /// When Cox started the agent, until its session opens.
    starting: Option<Instant>,
    /// The turn Cox asked of the agent, while it runs.
    turn: Option<Turn>,
    /// The tool calls that have not ended, by their ids, each with its
    /// kind, once the agent said it, when it started, and how long it
    /// waited for the human's permission, which is no part of its length.
    tools: HashMap<String, (Option<ToolKind>, Instant, Duration)>,
    /// What the agent asks the human, since when, and the tool call it
    /// asks permission for, until they answer.
    asked: Option<(Asked, Instant, Option<String>)>,
    measured: Vec<Measured>,
}

impl Meter {
    /// Cox starts an agent for the chat at `now`, in place of any it had:
    /// a turn of that one ends with it.
    pub fn starts(&mut self, now: Instant) {
        self.closed(now);
        self.starting = Some(now);
    }

    /// The agent Cox started did not start.
    pub fn not_started(&mut self) {
        if self.starting.take().is_some() {
            self.measured.push(Measured::NotStarted);
        }
    }

    /// The chat sent its agent a line at `now`, which starts a turn.
    pub fn prompted(&mut self, now: Instant) {
        self.turn.get_or_insert(Turn {
            since: now,
            said: false,
        });
    }

    /// The human answered what the agent asks at `now`.
    pub fn answered(&mut self, now: Instant) {
        self.waited(true, now);
    }

    /// The chat's sessions cost `more` than they did.
    pub fn cost(&mut self, more: Microdollars) {
        if more > Microdollars::default() {
            self.measured.push(Measured::Cost(more));
        }
    }

    /// Keeps `measured`, which the chat measured of what Cox runs around
    /// its agent, as its triggers.
    pub fn note(&mut self, measured: Measured) {
        self.measured.push(measured);
    }

    /// Takes in `event`, which the agent sent at `now`.
    pub fn hear(&mut self, event: &AgentEvent, now: Instant) {
        match event {
            AgentEvent::Opened { how, .. } => {
                if let Some(since) = self.starting.take() {
                    let how = match how {
                        Opened::New => "new",
                        Opened::Resumed => "resumed",
                        Opened::Retold { .. } => "retold",
                    };
                    let took = now.saturating_duration_since(since);
                    self.measured.push(Measured::Started { how, took });
                }
            }
            AgentEvent::ReplyText(_) | AgentEvent::ThoughtText(_) | AgentEvent::Plan(_) => {
                self.said(now);
            }
            AgentEvent::ToolCall {
                id, kind, result, ..
            } => {
                self.said(now);
                self.tool_call(id, *kind, *result, now);
            }
            AgentEvent::PermissionRequest { id, .. } => {
                self.asks(Asked::Permission, Some(id), now);
            }
            AgentEvent::Question { .. } => self.asks(Asked::Question, None, now),
            AgentEvent::PermissionDecided { .. } => {
                self.said(now);
                self.measured.push(Measured::Asks {
                    asked: Asked::Permission,
                    by_policy: true,
                });
            }
            // A line steered in once the turn had ended starts a turn of
            // its own on the agent's side, with no prompt of the chat's.
            AgentEvent::Steered => self.prompted(now),
            AgentEvent::TurnTokens(tokens) => self.measured.push(Measured::Tokens(*tokens)),
            AgentEvent::Usage(usage) if usage.size > 0 => {
                #[expect(
                    clippy::cast_precision_loss,
                    reason = "a context holds far fewer tokens than a float holds whole"
                )]
                let share = usage.used as f64 / usage.size as f64;
                self.measured.push(Measured::Context(share.min(1.0)));
            }
            AgentEvent::Compacted(compaction) => self.measured.push(Measured::Compacted {
                trigger: compaction.trigger,
                failed: compaction.failed.is_some(),
            }),
            AgentEvent::TurnEnded(reason) => self.turn_over(ended_for(*reason), now),
            AgentEvent::TurnFailed(_) => self.turn_over(Ended::Failed, now),
            AgentEvent::TurnLimited(_) => self.turn_over(Ended::Limited, now),
            AgentEvent::Closed(error) => {
                // An agent stopped as it started, as with its chat, did
                // not fail to.
                if self.starting.take().is_some() && error.is_some() {
                    self.measured.push(Measured::NotStarted);
                }
                self.closed(now);
            }
            _ => {}
        }
    }

    /// What was measured since this was last called.
    pub fn take(&mut self) -> Vec<Measured> {
        std::mem::take(&mut self.measured)
    }

    /// The agent said or did something at `now`: the first of the turn
    /// that runs tells how long it took to.
    fn said(&mut self, now: Instant) {
        if let Some(turn) = &mut self.turn
            && !std::mem::replace(&mut turn.said, true)
        {
            let took = now.saturating_duration_since(turn.since);
            self.measured.push(Measured::FirstOutput(took));
        }
    }

    /// Takes in news of the tool call `id`.
    fn tool_call(
        &mut self,
        id: &str,
        kind: Option<ToolKind>,
        result: Option<ToolCallResult>,
        now: Instant,
    ) {
        let Some(result) = result else {
            let (known, _, _) =
                self.tools
                    .entry(id.to_owned())
                    .or_insert((kind, now, Duration::ZERO));
            *known = kind.or(*known);
            return;
        };
        // A call that ends in the news that starts it took no time.
        let (known, since, waited) = self.tools.remove(id).unwrap_or((None, now, Duration::ZERO));
        self.measured.push(Measured::ToolCall {
            kind: kind.or(known),
            result,
            took: now.saturating_duration_since(since).saturating_sub(waited),
        });
    }

    /// The agent asks the human `asked` at `now`, of the tool call `tool`
    /// for a permission.
    fn asks(&mut self, asked: Asked, tool: Option<&str>, now: Instant) {
        self.said(now);
        self.measured.push(Measured::Asks {
            asked,
            by_policy: false,
        });
        self.asked = Some((asked, now, tool.map(str::to_owned)));
    }

    /// What the agent asks the human, if it does, was `answered` or not
    /// at `now`.
    fn waited(&mut self, answered: bool, now: Instant) {
        if let Some((asked, since, tool)) = self.asked.take() {
            let waited = now.saturating_duration_since(since);
            if let Some((_, _, paused)) = tool.and_then(|tool| self.tools.get_mut(&tool)) {
                *paused += waited;
            }
            self.measured.push(Measured::Waited {
                asked,
                answered,
                waited,
            });
        }
    }

    /// The turn that runs, if one does, ended as `ended` says at `now`,
    /// and with it what the agent asked, and the tool calls it left open.
    fn turn_over(&mut self, ended: Ended, now: Instant) {
        self.waited(false, now);
        self.tools.clear();
        if let Some(turn) = self.turn.take() {
            let took = now.saturating_duration_since(turn.since);
            self.measured.push(Measured::Turn { ended, took });
        }
    }

    /// The agent is gone at `now`: a turn that ran ends with it.
    fn closed(&mut self, now: Instant) {
        self.turn_over(Ended::Closed, now);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tool_call(id: &str, kind: Option<ToolKind>, result: Option<ToolCallResult>) -> AgentEvent {
        AgentEvent::ToolCall {
            id: id.to_owned(),
            title: None,
            kind,
            content: None,
            result,
        }
    }

    #[test]
    fn a_turn_is_measured_from_its_line_to_its_end_with_the_first_the_agent_said() {
        let mut meter = Meter::default();
        let start = Instant::now();
        let after = |seconds| start + Duration::from_secs(seconds);

        meter.prompted(start);
        meter.hear(&AgentEvent::Usage(usage(50, 200)), after(1));
        meter.hear(&AgentEvent::ThoughtText("hm".to_owned()), after(2));
        meter.hear(&AgentEvent::ReplyText("Done.".to_owned()), after(3));
        meter.hear(&AgentEvent::TurnEnded(StopReason::EndTurn), after(5));
        meter.hear(&AgentEvent::TurnEnded(StopReason::Cancelled), after(6));

        assert_eq!(
            meter.take(),
            [
                Measured::Context(0.25),
                Measured::FirstOutput(Duration::from_secs(2)),
                Measured::Turn {
                    ended: Ended::Done,
                    took: Duration::from_secs(5),
                },
            ],
            "what the agent stops of what it does by itself is no turn"
        );
        assert_eq!(meter.take(), []);
    }

    fn usage(used: u64, size: u64) -> cox_acp::Usage {
        cox_acp::Usage {
            used,
            size,
            cost: None,
        }
    }

    #[test]
    fn a_tool_call_keeps_the_kind_the_agent_said_as_it_started() {
        let mut meter = Meter::default();
        let start = Instant::now();

        meter.hear(&tool_call("a", Some(ToolKind::Execute), None), start);
        meter.hear(&tool_call("a", None, None), start);
        meter.hear(
            &tool_call("a", None, Some(ToolCallResult::Failed)),
            start + Duration::from_secs(90),
        );
        meter.hear(
            &tool_call("b", Some(ToolKind::Read), Some(ToolCallResult::Completed)),
            start,
        );

        assert_eq!(
            meter.take(),
            [
                Measured::ToolCall {
                    kind: Some(ToolKind::Execute),
                    result: ToolCallResult::Failed,
                    took: Duration::from_secs(90),
                },
                Measured::ToolCall {
                    kind: Some(ToolKind::Read),
                    result: ToolCallResult::Completed,
                    took: Duration::ZERO,
                },
            ]
        );
    }

    #[test]
    fn a_tool_call_s_length_leaves_out_its_wait_for_the_human_s_permission() {
        let mut meter = Meter::default();
        let start = Instant::now();
        let after = |seconds| start + Duration::from_secs(seconds);
        let asks = AgentEvent::PermissionRequest {
            id: "edit".to_owned(),
            title: None,
            content: None,
            options: Vec::new(),
        };

        meter.prompted(start);
        meter.hear(&tool_call("edit", Some(ToolKind::Edit), None), after(1));
        meter.hear(&asks, after(2));
        meter.answered(after(16));
        meter.hear(
            &tool_call("edit", None, Some(ToolCallResult::Completed)),
            after(17),
        );

        let lengths: Vec<_> = meter
            .take()
            .into_iter()
            .filter_map(|measured| match measured {
                Measured::ToolCall { took, .. } => Some(took),
                Measured::Waited { waited, .. } => Some(waited),
                _ => None,
            })
            .collect();
        assert_eq!(
            lengths,
            [Duration::from_secs(14), Duration::from_secs(2)],
            "the wait, then the call without it"
        );
    }

    #[test]
    fn what_the_agent_asks_waits_until_the_human_answers_or_the_turn_stops() {
        let mut meter = Meter::default();
        let start = Instant::now();
        let after = |seconds| start + Duration::from_secs(seconds);
        let question = AgentEvent::Question {
            message: String::new(),
            questions: Vec::new(),
        };

        meter.prompted(start);
        meter.hear(&question, after(1));
        meter.answered(after(31));
        meter.answered(after(32));
        meter.hear(&question, after(40));
        meter.hear(&AgentEvent::TurnEnded(StopReason::Cancelled), after(45));

        let asks = Measured::Asks {
            asked: Asked::Question,
            by_policy: false,
        };
        assert_eq!(
            meter.take(),
            [
                Measured::FirstOutput(Duration::from_secs(1)),
                asks.clone(),
                Measured::Waited {
                    asked: Asked::Question,
                    answered: true,
                    waited: Duration::from_secs(30),
                },
                asks,
                Measured::Waited {
                    asked: Asked::Question,
                    answered: false,
                    waited: Duration::from_secs(5),
                },
                Measured::Turn {
                    ended: Ended::Stopped,
                    took: Duration::from_secs(45),
                },
            ]
        );
    }

    #[test]
    fn an_agent_that_closes_with_an_error_before_its_session_opens_did_not_start() {
        let start = Instant::now();
        let closed = |error: Option<&str>| {
            let mut meter = Meter::default();
            meter.starts(start);
            meter.hear(&AgentEvent::Closed(error.map(str::to_owned)), start);
            meter.take()
        };

        assert_eq!(closed(Some("no such program")), [Measured::NotStarted]);
        assert_eq!(closed(None), [], "stopped as it started");
    }

    #[test]
    fn an_agent_started_in_place_of_one_at_work_ends_that_one_s_turn() {
        let mut meter = Meter::default();
        let start = Instant::now();
        let opened = AgentEvent::Opened {
            id: "s".to_owned(),
            how: Opened::Resumed,
            steers: false,
        };

        meter.starts(start);
        meter.hear(&opened, start + Duration::from_secs(2));
        meter.hear(&opened, start + Duration::from_secs(3));
        meter.prompted(start + Duration::from_secs(3));
        meter.starts(start + Duration::from_secs(10));
        meter.prompted(start + Duration::from_secs(11));
        meter.hear(
            &AgentEvent::TurnFailed("no".to_owned()),
            start + Duration::from_secs(12),
        );

        assert_eq!(
            meter.take(),
            [
                Measured::Started {
                    how: "resumed",
                    took: Duration::from_secs(2),
                },
                Measured::Turn {
                    ended: Ended::Closed,
                    took: Duration::from_secs(7),
                },
                Measured::Turn {
                    ended: Ended::Failed,
                    took: Duration::from_secs(1),
                },
            ]
        );
    }

    #[test]
    fn what_could_not_be_kept_is_counted_by_what_it_is() {
        use crate::telemetry::testing::{Collector, Held, labels};
        let collector = Collector::start();
        let telemetry = collector.telemetry();
        let mut meter = Meter::default();

        meter.note(Measured::NotKept("entry"));
        for measured in meter.take() {
            measured.record(&telemetry, "shop");
        }

        let sent = collector.sent_by(&telemetry);
        assert_eq!(sent.len(), 1, "{sent:?}");
        assert_eq!(sent[0].name, "cox.daemon.store.failures");
        assert_eq!(sent[0].labels, labels(&[("failed", "entry")]));
        assert_eq!(sent[0].held, Held::Total(1.0));
    }

    #[test]
    fn a_line_steered_in_after_the_turn_ended_starts_a_turn_of_its_own() {
        let mut meter = Meter::default();
        let start = Instant::now();
        let after = |seconds| start + Duration::from_secs(seconds);

        meter.prompted(start);
        meter.hear(&AgentEvent::Steered, after(1));
        meter.hear(&AgentEvent::TurnEnded(StopReason::EndTurn), after(4));
        meter.hear(&AgentEvent::Steered, after(5));
        meter.hear(&AgentEvent::TurnEnded(StopReason::EndTurn), after(7));

        let turn = |took| Measured::Turn {
            ended: Ended::Done,
            took: Duration::from_secs(took),
        };
        assert_eq!(meter.take(), [turn(4), turn(2)]);
    }
}
